//! worker: 색인·썸네일·동영상 작업, 폴더 감시, 주기 작업, 그리고 media 서버(포트 8081)를 한 프로세스에서 돌린다.
pub mod status;
pub mod budget;
pub mod cleanup;
pub mod clip;
pub mod derive;
pub mod embtags;
pub mod env;
pub mod geo;
pub mod metadata;
pub mod motion;
pub mod placeholder;
pub mod reconcile;
pub mod sync;
pub mod vdevice;
pub mod vmeta;
pub mod warm;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use deadpool_postgres::Pool;
use futures::future::BoxFuture;
use serde_json::{json, Value as J};
use tokio::sync::Notify;

use crate::config::{self, Settings, Source};
use crate::db::{self, Db, DbError};
use crate::jobs::{self, Job};

/// 작업 처리 중 생기는 오류의 종류 (예전 파이썬 예외 클래스들)
#[derive(Debug)]
pub enum JobErr {
    /// 아직 처리할 때가 아니다. 시도 횟수를 쓰지 않고 delay 초 뒤에 다시 실행한다.
    Defer(f64),
    /// 일시적 문제. 백오프로 재시도한다.
    Transient(String),
    /// 페이로드가 잘못되었다. 재시도하지 않는다.
    Bad(String),
    /// 파일이 손상되었거나 지원하지 않는 형식. 재시도하지 않는다.
    Media(String),
    /// ffprobe/ffmpeg 실행 실패·시간 초과 (일시적일 수 있다)
    Tool(String),
    /// 파일이 없거나 읽을 권한이 없다 (복사 중일 수 있다)
    Missing,
}

impl fmt::Display for JobErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobErr::Defer(d) => write!(f, "defer {d}"),
            JobErr::Transient(s) => write!(f, "transient: {s}"),
            JobErr::Bad(s) => write!(f, "bad job: {s}"),
            JobErr::Media(s) => write!(f, "media: {s}"),
            JobErr::Tool(s) => write!(f, "tool: {s}"),
            JobErr::Missing => write!(f, "missing"),
        }
    }
}
impl std::error::Error for JobErr {}

pub fn bad(msg: &str) -> anyhow::Error {
    JobErr::Bad(msg.to_string()).into()
}

fn realpath(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// 소스 루트 안의 실제 경로. 상위 디렉터리의 심볼릭 링크가 루트 밖을 가리키면 거부한다.
pub fn full_path(source: &Source, rel: &str) -> Result<PathBuf, JobErr> {
    let parts: Vec<&str> = if rel.is_empty() { vec![] } else { rel.split('/').collect() };
    if rel.starts_with('/') || rel.contains('\0') || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") {
        return Err(JobErr::Bad("invalid relative path".into()));
    }
    let root = realpath(Path::new(&source.root));
    if parts.is_empty() {
        return Ok(root);
    }
    let mut parent = root.clone();
    for p in &parts[..parts.len() - 1] {
        parent.push(p);
    }
    let parent = realpath(&parent);
    if parent != root && !parent.starts_with(&root) {
        return Err(JobErr::Bad("path escapes source root".into()));
    }
    Ok(parent.join(parts[parts.len() - 1]))
}

/// 파일 수정 시각 (나노초)
pub fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    m.mtime() * 1_000_000_000 + m.mtime_nsec()
}

// ---------------------------------------------------------------- 멈춤 신호

/// 모든 스레드가 함께 보는 멈춤 신호 (파이썬 threading.Event 대신)
#[derive(Clone, Default)]
pub struct Stop {
    flag: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl Stop {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_set(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
    pub fn set(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
    /// 최대 d 동안 쉰다. 멈춤 신호가 오면 바로 돌아온다.
    pub async fn wait(&self, d: Duration) {
        if self.is_set() {
            return;
        }
        let n = self.notify.notified();
        tokio::pin!(n);
        n.as_mut().enable();
        if self.is_set() {
            return;
        }
        let _ = tokio::time::timeout(d, n).await;
    }
}

// ---------------------------------------------------------------- 작업 처리

const JOB_TYPES_ITEM: &[&str] = &["sync_path", "derive", "placeholder", "geo_fetch", "clip"];
/// 폴더를 훑는 작업은 오래 걸린다. 한 줄을 따로 두어 훑는 동안에도 찾은 사진이 바로 색인·표시되게 한다.
const JOB_TYPES_SCAN: &[&str] = &["sync_dir", "sync_folder", "reconcile"];
const JOB_TYPES_INTERACTIVE: &[&str] = &["derive", "placeholder"];
const LEASE_SECONDS: f64 = 300.0;
/// 일이 없을 때 최대로 자는 시간. 평소에는 작업이 등록되면(LISTEN) 바로 깨고,
/// 미뤄 둔 작업이 있으면 그 시각에 깬다. 정해진 간격으로 DB 를 묻지 않아 NAS 디스크가 잠들 수 있다.
const IDLE_MAX: Duration = Duration::from_secs(6 * 3600);
const DB_RETRY: Duration = Duration::from_secs(5);
const PROGRESS_EVERY: u64 = 100;

/// 새 작업 알림 (LISTEN job_ready). 모든 작업 스레드가 함께 기다린다.
static JOB_READY: std::sync::OnceLock<Arc<Notify>> = std::sync::OnceLock::new();

fn job_ready() -> Arc<Notify> {
    JOB_READY.get_or_init(|| Arc::new(Notify::new())).clone()
}

/// 사진 폴더에 변화가 있었다는 신호 (폴더 훑기 작업이 끝날 때). 주기 작업은 이 신호 뒤에만 돈다.
static KICK: std::sync::OnceLock<Arc<Notify>> = std::sync::OnceLock::new();
static LAST_KICK: Mutex<Option<Instant>> = Mutex::new(None);

fn kick_signal() -> Arc<Notify> {
    KICK.get_or_init(|| Arc::new(Notify::new())).clone()
}

pub fn kick() {
    *LAST_KICK.lock().unwrap() = Some(Instant::now());
    kick_signal().notify_one();
}

struct Progress {
    n: u64,
    busy: f64,
    t0: Instant,
}
static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);

/// 미리보기 생성 속도를 100건마다 한 줄 남긴다
fn progress(seconds: f64) {
    let mut g = PROGRESS.lock().unwrap();
    let p = g.get_or_insert_with(|| Progress { n: 0, busy: 0.0, t0: Instant::now() });
    p.n += 1;
    p.busy += seconds;
    if p.n % PROGRESS_EVERY != 0 {
        return;
    }
    let wall = p.t0.elapsed().as_secs_f64().max(1.0);
    tracing::info!("derive progress: {} done, avg {:.2}s per photo, {:.1} photos/s overall", p.n, p.busy / p.n as f64, p.n as f64 / wall);
}

async fn process(conn: &mut Db, pool: &Pool, settings: &Settings, job: &Job) -> anyhow::Result<()> {
    match job.job_type.as_str() {
        "derive" => {
            let t0 = Instant::now();
            let part = if job.p_str("part").as_deref() == Some(derive::LARGE) { derive::LARGE } else { derive::THUMB };
            let id = derive::parse_asset_id(job.p_str("asset_id"))?;
            let r = derive::derive_asset(conn, settings, id, part, job.p_str("diag_trace_id")).await?;
            tracing::debug!("derive job={} result={r}", job.id);
            progress(t0.elapsed().as_secs_f64());
            return Ok(());
        }
        "placeholder" => {
            let id = derive::parse_asset_id(job.p_str("asset_id"))?;
            let src = job.payload.get("src").map(truthy).unwrap_or(false);
            let r = placeholder::make_for_asset(conn, settings, &id.to_string(), src).await?;
            tracing::debug!("placeholder job={} result={r}", job.id);
            return Ok(());
        }
        "geo_fetch" => {
            geo::run(settings, &job.payload).await;
            return Ok(());
        }
        "reconcile" => {
            // 사용자가 새로고침했을 때: 폴더 mtime 을 한 번 대조한다 (1분에 한 번까지)
            if begin(conn, "reconcile", 60.0, false).await? {
                let r = reconcile::incremental(conn, settings).await?;
                finish(conn, "reconcile", r.clone()).await?;
                tracing::info!("reconcile (user refresh) {r}");
            }
            kick();
            return Ok(());
        }
        "clip" => {
            let id = derive::parse_asset_id(job.p_str("asset_id"))?;
            let r = clip::make(conn, settings, &id.to_string()).await?;
            tracing::debug!("clip job={} result={r}", job.id);
            return Ok(());
        }
        _ => {}
    }
    let source = job.p_str("source_key").and_then(|k| settings.source(&k).cloned());
    let rel = job.payload.get("relative_path").and_then(|v| v.as_str()).map(|s| s.to_string());
    let (Some(source), Some(rel)) = (source, rel) else { return Err(bad("invalid payload")) };
    let hb_pool = pool.clone();
    let hb_job = job.clone();
    let heartbeat = move || -> BoxFuture<'static, ()> {
        let pool = hb_pool.clone();
        let job = hb_job.clone();
        Box::pin(async move {
            if let Ok(c) = db::get(&pool).await {
                let _ = jobs::extend_lease(&c, &job, LEASE_SECONDS).await;
            }
        })
    };
    match job.job_type.as_str() {
        "sync_path" => {
            let r = sync::sync_path(conn, settings, &source, &rel).await?;
            tracing::debug!("sync_path job={} result={r}", job.id);
        }
        "sync_folder" => {
            // 주기 보정이 등록하는 얕은(직접 항목만) 대조
            let r = sync::sync_dir(conn, settings, &source, &rel, false, Some(&heartbeat)).await?;
            tracing::info!("sync_folder job={} {r}", job.id);
        }
        "sync_dir" => {
            let r = sync::sync_dir(conn, settings, &source, &rel, true, Some(&heartbeat)).await?;
            tracing::info!("sync_dir job={} {r}", job.id);
        }
        _ => return Err(bad("unknown job type")),
    }
    kick();
    Ok(())
}

fn truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64() != Some(0.0),
        J::String(s) => !s.is_empty(),
        J::Array(a) => !a.is_empty(),
        J::Object(o) => !o.is_empty(),
    }
}

/// 로그용 DB 오류 설명 (SQLSTATE 와 첫 줄). DETAIL 에는 값(경로 등)이 섞일 수 있어 넣지 않는다.
fn db_error_text(e: &DbError) -> String {
    match e {
        DbError::Pg(pe) => {
            let state = pe.code().map(|c| c.code().to_string()).unwrap_or_else(|| "-".into());
            let msg = pe.as_db_error().map(|d| d.message().to_string()).unwrap_or_else(|| pe.to_string());
            let first: String = msg.lines().next().unwrap_or("").chars().take(200).collect();
            format!("DbError sqlstate={state}: {first}")
        }
        other => other.to_string(),
    }
}

fn err_kind(e: &anyhow::Error) -> String {
    // 경로가 섞일 수 있어 메시지는 남기지 않고 종류만 기록한다
    if let Some(io) = e.downcast_ref::<std::io::Error>() {
        return format!("{:?}", io.kind());
    }
    let s = format!("{e}");
    s.split(':').next().unwrap_or("error").chars().take(40).collect()
}

/// 작업 하나를 실행하고 결과를 큐에 보고한다. 연결 문제 같은 DB 오류는 호출자에게 돌려준다.
async fn handle(conn: &mut Db, pool: &Pool, settings: &Settings, job: &Job) -> Result<(), DbError> {
    let r = process(conn, pool, settings, job).await;
    if conn.in_tx() {
        let _ = conn.rollback().await;
    }
    let e = match r {
        Ok(()) => {
            jobs::complete(conn, job).await?;
            return Ok(());
        }
        Err(e) => e,
    };
    if let Some(je) = e.downcast_ref::<JobErr>() {
        match je {
            JobErr::Defer(d) => {
                jobs::defer(conn, job, *d).await?;
            }
            JobErr::Bad(m) => {
                tracing::error!("job {} rejected: {m}", job.id);
                jobs::fail(conn, job, "bad_job", &format!("bad job: {m}"), false).await?;
            }
            JobErr::Transient(_) | JobErr::Tool(_) => {
                tracing::warn!("job {} transient failure: {je}", job.id);
                let name = if matches!(je, JobErr::Tool(_)) { "ToolError" } else { "Transient" };
                jobs::fail(conn, job, "transient", name, true).await?;
            }
            JobErr::Media(_) | JobErr::Missing => {
                tracing::warn!("job {} failed: {}", job.id, if matches!(je, JobErr::Missing) { "Missing" } else { "MediaError" });
                jobs::fail(conn, job, "unexpected", if matches!(je, JobErr::Missing) { "FileNotFoundError" } else { "MediaError" }, true).await?;
            }
        }
        return Ok(());
    }
    if let Some(de) = db::db_err(&e) {
        let state = de.sqlstate().unwrap_or("");
        if state.starts_with("22") {
            // 이 작업의 데이터가 DB 에 맞지 않는다. 연결은 멀쩡하므로 이 작업만 실패로 기록한다.
            tracing::warn!("job {} ({}) data error: {}", job.id, job.job_type, db_error_text(de));
            jobs::fail(conn, job, "db_data", &db_error_text(de), false).await?;
            return Ok(());
        }
        if state.starts_with("23") {
            tracing::warn!("job {} ({}) integrity error: {}", job.id, job.job_type, db_error_text(de));
            jobs::fail(conn, job, "db_integrity", &db_error_text(de), true).await?;
            return Ok(());
        }
        return Err(match e.downcast::<DbError>() {
            Ok(d) => d,
            Err(other) => DbError::Pool(other.to_string()),
        });
    }
    tracing::warn!("job {} failed: {}", job.id, err_kind(&e));
    tracing::debug!("job {} failure detail: {e:#}", job.id);
    jobs::fail(conn, job, "unexpected", &err_kind(&e), true).await?;
    Ok(())
}

/// 작업을 하나씩 가져와 처리한다. 전용 스레드와 그 스레드의 런타임에서 돈다.
async fn worker_loop(settings: Arc<Settings>, stop: Stop, job_types: &'static [&'static str], interactive_only: bool) {
    let pool = match db::make_pool(&settings.database_url, 2, Duration::from_secs(30)) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("worker pool: {e}");
            return;
        }
    };
    let ready = job_ready();
    while !stop.is_set() {
        let r: Result<bool, DbError> = async {
            let mut conn = db::get(&pool).await?;
            let notified = ready.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            match jobs::claim(&conn, job_types, LEASE_SECONDS, interactive_only).await? {
                None => {
                    let due = jobs::next_due(&conn, job_types).await?;
                    drop(conn);
                    let nap = match due {
                        Some(sec) => Duration::from_secs_f64(sec.clamp(0.05, IDLE_MAX.as_secs_f64())),
                        None => IDLE_MAX,
                    };
                    tokio::select! {
                        _ = notified => {}
                        _ = stop.wait(nap) => {}
                    }
                    Ok(false)
                }
                Some(job) => {
                    // 메모리 예산의 화면 몫은 줄이 아니라 작업 우선순위로 정한다 (배경 줄도 화면 작업을 먼저 집어 온다)
                    budget::set_interactive(job.priority >= jobs::INTERACTIVE_PRIORITY);
                    handle(&mut conn, &pool, &settings, &job).await?;
                    status::maybe_write(&settings.derivative_root);
                    Ok(true)
                }
            }
        }
        .await;
        if let Err(e) = r {
            tracing::warn!("db error ({}); retrying in {}s", db_error_text(&e), DB_RETRY.as_secs());
            stop.wait(DB_RETRY).await;
        }
    }
}

// ---------------------------------------------------------------- 주기 작업

const TICK: Duration = Duration::from_secs(60);
/// 마지막 변화(또는 시작) 뒤 이 시간 동안만 주기 작업을 돌린다 (SCHEDULER_ACTIVE_MINUTES, 기본 30). 그 뒤로는 다음 변화까지 아무것도 하지 않는다.
fn active_window() -> Duration {
    let m: f64 = std::env::var("SCHEDULER_ACTIVE_MINUTES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(30.0);
    Duration::from_secs_f64(m.max(0.5) * 60.0)
}

async fn begin(conn: &Db, task: &str, min_interval: f64, force: bool) -> Result<bool, DbError> {
    Ok(conn
        .qn1(
            "INSERT INTO maintenance_runs (task, last_started_at) VALUES (%(task)s, now()) \
             ON CONFLICT (task) DO UPDATE SET last_started_at = now(), last_finished_at = NULL \
             WHERE %(force)s OR maintenance_runs.last_started_at < now() - make_interval(secs => %(min)s::float8) \
             RETURNING task",
            vec![("task", task.into()), ("force", force.into()), ("min", min_interval.min(NEVER).into())],
        )
        .await?
        .is_some())
}

async fn finish(conn: &Db, task: &str, result: J) -> Result<(), DbError> {
    conn.exec("UPDATE maintenance_runs SET last_finished_at = now(), last_result = %s WHERE task = %s", crate::args![result, task]).await?;
    Ok(())
}

async fn run_task(name: &str, conn: &mut Db, settings: &Settings, stop: &Stop) -> anyhow::Result<J> {
    match name {
        "reconcile" => reconcile::incremental(conn, settings).await,
        "warm" => warm::run(conn, settings).await,
        "motion_scan" => motion::scan_pending(conn, settings, stop, 90.0, 200).await,
        "video_meta" => vmeta::scan_pending(conn, settings, stop, 60.0, 50).await,
        "embedded_tags" => embtags::scan_pending(conn, settings, stop, 60.0, 200).await,
        "env_scan" => env::scan(conn, settings, stop, env::BUDGET_SECONDS).await,
        "full_reconcile" => reconcile::full(conn, settings).await,

        "cache_cleanup" => cleanup::run(conn, settings, stop).await,
        _ => Ok(json!({})),
    }
}

/// (이름, 최소 간격 초, 시작 시 강제 실행). 간격이 0 이하면 그 작업은 끈다.
/// 폴더 대조(reconcile)는 시작할 때 한 번만 한다: 그 뒤의 변화는 폴더 감시(inotify)와 사용자의 새로고침이 맡는다.
/// INDEX_INCREMENTAL_INTERVAL_MINUTES 를 0 보다 크게 주면 예전처럼 주기 대조도 한다 (변화가 있은 뒤 30분 안에서만).
/// "시작할 때만" 을 나타내는 간격. Postgres interval 범위 안이어야 한다 (1e12초는 넘쳐서 매번 오류가 났다).
const NEVER: f64 = 3.0e9;

fn tasks(settings: &Settings) -> Vec<(&'static str, f64, bool)> {
    let periodic = if settings.reconcile_interval_minutes > 0.0 { settings.reconcile_interval_minutes * 60.0 } else { NEVER };
    vec![
        ("reconcile", periodic, true),
        ("warm", settings.warm_interval_minutes * 60.0, true),
        ("motion_scan", 300.0, true),
        ("video_meta", 120.0, true),
        ("embedded_tags", 120.0, true),
        ("env_scan", 60.0, true),
        ("full_reconcile", settings.full_reconcile_interval_hours * 3600.0, false),
        ("cache_cleanup", settings.cache_cleanup_interval_hours * 3600.0, false),
    ]
}

async fn run_due(conn: &mut Db, settings: &Settings, stop: &Stop, first: bool) -> Result<(), DbError> {
    for (name, interval, force_first) in tasks(settings) {
        if stop.is_set() {
            break;
        }
        if interval <= 0.0 || !begin(conn, name, interval, first && force_first).await? {
            continue;
        }
        let r = run_task(name, conn, settings, stop).await;
        if conn.in_tx() {
            let _ = conn.rollback().await;
        }
        let result = match r {
            Ok(v) => v,
            Err(e) => {
                if let Some(de) = db::db_err(&e) {
                    if !de.sqlstate().map(|s| s.starts_with("22") || s.starts_with("23")).unwrap_or(false) {
                        return Err(match e.downcast::<DbError>() {
                            Ok(d) => d,
                            Err(o) => DbError::Pool(o.to_string()),
                        });
                    }
                }
                // 한 작업의 실패가 스케줄러 전체를 멈추지 않게 한다. 경로가 섞일 수 있어 종류만 기록한다.
                tracing::warn!("maintenance task {name} failed ({})", err_kind(&e));
                tracing::debug!("maintenance task {name} detail: {e:#}");
                json!({"error": err_kind(&e)})
            }
        };
        finish(conn, name, result).await?;
    }
    Ok(())
}

async fn scheduler_loop(settings: Arc<Settings>, stop: Stop) {
    let pool = match db::make_pool(&settings.database_url, 2, Duration::from_secs(30)) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("scheduler pool: {e}");
            return;
        }
    };
    let mut first = true;
    let mut fails: u32 = 0;
    let started = Instant::now();
    let signal = kick_signal();
    while !stop.is_set() {
        // 시작 직후나 사진 폴더에 변화가 있은 뒤 30분 동안만 주기 작업을 돌린다. 그 밖에는 다음 변화까지 잔다.
        let since = LAST_KICK.lock().unwrap().map(|t| t.elapsed()).unwrap_or(started.elapsed()).min(started.elapsed());
        if !first && since > active_window() {
            tokio::select! {
                _ = signal.notified() => {}
                _ = stop.wait(Duration::from_secs(24 * 3600)) => {}
            }
            continue;
        }
        let r: Result<(), DbError> = async {
            let mut conn = db::get(&pool).await?;
            run_due(&mut conn, &settings, &stop, first).await
        }
        .await;
        match r {
            Ok(()) => {
                first = false;
                fails = 0;
            }
            Err(e) => {
                // 같은 오류로 몇 초마다 디스크(로그·DB)를 깨우지 않게 점점 길게 쉰다: 5초 → 최대 10분.
                let wait = Duration::from_secs((DB_RETRY.as_secs() << fails.min(7)).min(600));
                fails += 1;
                tracing::warn!("scheduler db error ({}); retrying in {}s", db_error_text(&e), wait.as_secs());
                stop.wait(wait).await;
                continue;
            }
        }
        stop.wait(TICK).await;
    }
}

/// 비동기 루프 하나를 전용 OS 스레드와 그 스레드만의 런타임에서 돌린다.
/// 파일 읽기·이미지 처리처럼 막히는 일이 api 응답이나 media 서버를 붙잡지 않게 한다.
fn spawn_thread<F, Fut>(name: String, f: F) -> std::thread::JoinHandle<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()>,
{
    std::thread::Builder::new()
        .name(name)
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(4).build().expect("runtime");
            rt.block_on(f());
        })
        .expect("thread")
}

/// LISTEN job_ready 를 받아 작업 스레드들을 깨운다. 연결이 끊기면 다시 붙는다.
async fn listen_loop(url: String, stop: Stop) {
    let ready = job_ready();
    while !stop.is_set() {
        match db::listen(&url, &[jobs::JOB_CHANNEL]).await {
            Ok((_client, mut rx)) => {
                // 끊긴 동안 놓친 알림이 있을 수 있다
                ready.notify_waiters();
                loop {
                tokio::select! {
                    m = rx.recv() => match m {
                        Some(_) => ready.notify_waiters(),
                        None => break,
                    },
                    _ = stop.wait(Duration::from_secs(3600)) => if stop.is_set() { return },
                }
                }
            }
            Err(e) => tracing::warn!("listen failed ({e}); retrying in {}s", DB_RETRY.as_secs()),
        }
        stop.wait(DB_RETRY).await;
    }
}

const WATCH_RETRY: Duration = Duration::from_secs(5);

fn env_on(name: &str, default: &str) -> bool {
    let v = std::env::var(name).unwrap_or_else(|_| default.into());
    matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub async fn main() -> anyhow::Result<()> {
    let stop = Stop::new();
    {
        let stop = stop.clone();
        tokio::spawn(async move {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal");
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            tracing::info!("stopping");
            stop.set();
        });
    }
    let settings0 = config::load_settings()?;
    db::ensure_schema(&settings0.database_url).await?;
    let env = config::env_map();
    config::ensure_secret(&config::secret_path(&env), Some(&settings0.database_url)).await;
    // 올리기 임시 폴더: api(다른 uid)가 쓸 수 있게 한다 (남의 파일은 못 지우는 sticky 비트)
    {
        use std::os::unix::fs::PermissionsExt;
        let spool = std::env::var("UPLOAD_TMP_DIR").unwrap_or_else(|_| "/app-upload".into());
        if Path::new(&spool).is_dir() {
            if let Err(e) = std::fs::set_permissions(&spool, std::fs::Permissions::from_mode(0o1777)) {
                tracing::warn!("upload spool dir not prepared: {:?}", e.kind());
            }
        }
    }
    // 앱 폴더(library): 처음에 shared(공용), users(개인) 를 만들고 api(다른 uid)가 올린 파일을 쓸 수 있게 한다.
    // 시놀로지 계정만 쓰는 방식(AUTH_MODE=dsm)에서는 아무것도 하지 않는다.
    let app_accounts = std::env::var("AUTH_MODE").map(|m| m.trim().to_lowercase() != "dsm").unwrap_or(false);
    if let Some(lib) = std::env::var("LIBRARY_PREP_DIR").ok().filter(|l| app_accounts && !l.is_empty()) {
        prepare_library(Path::new(&lib));
    }
    // 비밀값 파일을 만든 뒤 설정을 다시 읽는다 (media 서버가 서명 확인에 쓴다)
    let settings = Arc::new(config::load_settings()?);

    tokio::spawn(listen_loop(settings.database_url.clone(), stop.clone()));
    // 작업을 도는 곳은 이 worker 하나뿐이다. 업데이트·재시작으로 끊긴 작업과 만들던 파생은 지금 바로 되돌린다.
    // 그냥 두면 작업은 임대(5분)가, 파생은 10분이 지나야 다시 잡혀서 그 사이 그 썸네일 칸이 멈춰 있다.
    if let Ok(pool) = db::make_pool(&settings.database_url, 1, Duration::from_secs(10)) {
        if let Ok(conn) = db::get(&pool).await {
            let j = conn.exec("UPDATE jobs SET status = 'queued', lease_until = NULL, next_attempt_at = now() WHERE status = 'running'", crate::args![]).await;
            let d = conn.exec("UPDATE derivatives SET status = 'queued', updated_at = now() WHERE status = 'processing'", crate::args![]).await;
            // 설정에서 빠진 소스(예: 0.78.0 에서 없앤 앱 폴더의 공용 폴더)의 사진·폴더는 "없어짐"으로 둔다: 화면에 남아 보이지 않게
            let keys: Vec<String> = settings.sources.iter().map(|s| s.key.clone()).collect();
            let a = conn
                .exec("UPDATE assets SET status = 'missing', updated_at = now() WHERE source_key <> ALL(%s) AND status <> 'missing'", crate::args![keys.clone()])
                .await;
            let f = conn.exec("UPDATE folders SET missing_at = now() WHERE source_key <> ALL(%s) AND missing_at IS NULL", crate::args![keys]).await;
            match (a, f) {
                (Ok(x), Ok(y)) if x + y > 0 => tracing::info!("sources no longer configured: marked {x} photos, {y} folders as missing"),
                (Err(e), _) | (_, Err(e)) => tracing::warn!("removed-source cleanup failed ({})", db_error_text(&e)),
                _ => {}
            }
            match (j, d) {
                (Ok(a), Ok(b)) if a + b > 0 => tracing::info!("recovered {a} interrupted jobs, {b} interrupted derivatives"),
                (Err(e), _) | (_, Err(e)) => tracing::warn!("startup recovery failed ({})", db_error_text(&e)),
                _ => {}
            }
        }
    }

    // media 서버 (예전 media 컨테이너): api 가 원본 동영상·사진을 받아 가는 내부 서버
    if env_on("MEDIA_ENABLED", "1") {
        let st = settings.clone();
        let addr = std::env::var("MEDIA_BIND").unwrap_or_else(|_| "0.0.0.0:8081".into());
        tokio::spawn(async move {
            loop {
                if let Err(e) = crate::media_server::run_standalone(st.clone(), &addr).await {
                    tracing::error!("media server stopped ({e}); restarting in 5s");
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    }

    // ffmpeg 자리 잠금 파일을 미리 만들어 둔다 (api 는 다른 uid 라 만들 수 없고 읽기로 열어 잠근다)
    crate::proc::prepare_ffmpeg_locks();
    crate::proc::set_slot_wait_unbounded();
    crate::proc::log_lock_selftest("worker");
    status::write_now(&settings.derivative_root);
    // 폴더 감시 (예전 watcher 컨테이너). 죽어도 작업 처리는 계속하고, 잠시 뒤 다시 시작한다.
    let mut threads = Vec::new();
    if env_on("WATCHER_ENABLED", "1") {
        let st = settings.clone();
        let stop2 = stop.clone();
        let rt = tokio::runtime::Handle::current();
        threads.push(
            std::thread::Builder::new()
                .name("watcher".into())
                .spawn(move || {
                    let pool = match db::make_pool(&st.database_url, 1, Duration::from_secs(10)) {
                        Ok(p) => p,
                        Err(e) => {
                            tracing::error!("watcher pool: {e}");
                            return;
                        }
                    };
                    while !stop2.is_set() {
                        match crate::watcher::run(st.clone(), pool.clone(), stop2.clone(), rt.clone()) {
                            Ok(()) => return,
                            Err(e) => {
                                tracing::warn!("watcher stopped ({e}); restarting in {}s", WATCH_RETRY.as_secs());
                                std::thread::sleep(WATCH_RETRY);
                            }
                        }
                    }
                })?,
        );
    }

    for i in 0..settings.worker_concurrency {
        let (st, sp) = (settings.clone(), stop.clone());
        threads.push(spawn_thread(format!("worker-{i}"), move || worker_loop(st, sp, JOB_TYPES_ITEM, false)));
    }
    // 화면이 요청한 썸네일만 맡는 전담 줄: 배경 작업이 바빠도 보이는 사진은 바로 만든다
    for i in 0..settings.interactive_workers {
        let (st, sp) = (settings.clone(), stop.clone());
        threads.push(spawn_thread(format!("interactive-{i}"), move || worker_loop(st, sp, JOB_TYPES_INTERACTIVE, true)));
    }
    {
        let (st, sp) = (settings.clone(), stop.clone());
        threads.push(spawn_thread("scanner".into(), move || worker_loop(st, sp, JOB_TYPES_SCAN, false)));
    }
    {
        let (st, sp) = (settings.clone(), stop.clone());
        threads.push(spawn_thread("scheduler".into(), move || scheduler_loop(st, sp)));
    }
    let lim = budget::limits();
    tracing::info!(
        "worker started concurrency={} interactive={} scanners=1 derive_mem_mb={} reserve_mb={} max_single_mb={} ffmpeg_parallel={}",
        settings.worker_concurrency,
        settings.interactive_workers,
        lim.total,
        lim.reserve,
        lim.max_single,
        crate::proc::ffmpeg_parallel()
    );
    while !stop.is_set() {
        stop.wait(Duration::from_secs(1)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    for t in threads {
        while !t.is_finished() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    Ok(())
}

/// 앱 폴더를 준비한다 (0.78.0: 개인 폴더 전용, <앱 폴더>/<계정>). api(다른 uid)가 계정 폴더를 만들 수 있게 1777 로 두고,
/// 예전 구조가 있으면 옮긴다: users/<계정>(0.77) 과 homes/<계정>/Photos(0.75~0.76) 를 <계정> 으로.
/// 옮기기는 같은 디스크 안의 이름 바꾸기라 사진을 복사하지 않는다. 새 자리에 이미 무언가 있으면 건드리지 않는다.
/// 예전 공용 폴더(shared, photo)는 그대로 둔다: 앱에서는 더 보이지 않으니 필요한 사진은 계정 폴더로 직접 옮긴다.
pub fn prepare_library(lib: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let r = std::fs::create_dir_all(lib).and_then(|_| std::fs::set_permissions(lib, std::fs::Permissions::from_mode(0o1777)));
    if let Err(e) = r {
        tracing::warn!("library folder not prepared: {:?}", e.kind());
    }
    let moved = |from: &Path, to: &Path| {
        if !from.is_dir() || to.exists() {
            return;
        }
        match std::fs::rename(from, to) {
            Ok(()) => {
                // 옮긴 폴더는 수정 시각이 예전 그대로라 "바뀐 폴더"로 잡히지 않는다: 표시 파일을 만들었다 지워 시각을 지금으로 바꾼다
                let mark = to.join(".moved");
                if std::fs::write(&mark, b"").is_ok() {
                    let _ = std::fs::remove_file(&mark);
                }
                tracing::info!("library: moved a personal folder to the new layout");
            }
            Err(err) => tracing::warn!("library: personal folder not moved: {:?}", err.kind()),
        }
    };
    for (old, sub) in [("users", ""), ("homes", crate::config::HOMES_PHOTO_DIR)] {
        let old_dir = lib.join(old);
        let Ok(rd) = std::fs::read_dir(&old_dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name();
            if crate::config::LIBRARY_RESERVED.contains(&name.to_string_lossy().to_lowercase().as_str()) {
                continue;
            }
            let from = if sub.is_empty() { e.path() } else { e.path().join(sub) };
            moved(&from, &lib.join(&name));
            if !sub.is_empty() {
                let _ = std::fs::remove_dir(e.path());
            }
        }
        let _ = std::fs::remove_dir(&old_dir);
    }
    for old in ["shared", "photo"] {
        let d = lib.join(old);
        if d.is_dir() && std::fs::read_dir(&d).map(|mut r| r.next().is_some()).unwrap_or(false) {
            tracing::warn!("library/{old} is no longer shown (the app folder holds personal folders only); move its photos into an account folder");
        }
    }
}
