//! `photos diag` — 사진이 안 보일 때 원인을 한 번에 보여 주는 진단. 읽기만 하고 아무것도 바꾸지 않는다.
use crate::config::{self, HOMES_PHOTO_DIR};
use crate::db::{self, RowExt};
use std::time::Duration;

macro_rules! w {
    ($o:expr, $($t:tt)*) => {{ use std::fmt::Write; let _ = writeln!($o, $($t)*); }};
}

/// 명령줄: `photos diag`
pub async fn run() -> anyhow::Result<()> {
    let st = config::load_settings()?;
    let pool = db::make_pool(&st.database_url, 1, Duration::from_secs(30))?;
    print!("{}", report(&st, &pool, None).await?);
    Ok(())
}

/// 진단 글. me = (지금 화면을 보는 사람의 DSM 자격, 계정). 없으면 가장 최근 세션으로 DSM 에 묻는다.
pub async fn report(st: &config::Settings, pool: &deadpool_postgres::Pool, me: Option<(crate::dsm::DsmCredentials, String, i64)>) -> anyhow::Result<String> {
    let mut o = String::new();
    let o = &mut o;
    w!(o, "photos {} 진단 · {}", env!("CARGO_PKG_VERSION"), chrono::Utc::now().to_rfc3339());
    if let Some((_, a, id)) = &me {
        w!(o, "보는 사람: {a} (user {id})");
    }
    
    w!(o, "\n[설정된 사진 폴더 NAS_SOURCES]");
    for s in &st.sources {
        let n = std::fs::read_dir(&s.root).map(|d| d.count().to_string()).unwrap_or_else(|e| format!("읽기 실패: {e}"));
        w!(o, "  key={} type={} root={} dsm={} (컨테이너 안 항목 {n}개)", s.key, s.type_, s.root, s.dsm_path);
    }
    let conn = db::get(pool).await?;
    fn fmt(v: &db::Val) -> String {
        match v {
            db::Val::Null => "-".into(),
            db::Val::Bool(b) => b.to_string(),
            db::Val::Int(i) => i.to_string(),
            db::Val::Float(f) => f.to_string(),
            db::Val::Str(x) | db::Val::Numeric(x) => x.clone(),
            db::Val::Ts(t) => t.to_rfc3339(),
            o => format!("{o:?}"),
        }
    }
    fn show(o: &mut String, title: &str, rows: &[tokio_postgres::Row]) {
        w!(o, "\n[{title}]");
        if rows.is_empty() {
            w!(o, "  (없음)");
        }
        for r in rows {
            w!(o, "  {}", r.vals().iter().map(fmt).collect::<Vec<_>>().join(" | "));
        }
    }
    let q = |sql: &'static str| conn.q(sql, crate::args![]);
    show(o, "폴더: 소스별 (key | 전체 | 없어진 것)", &q("SELECT source_key, count(*), count(missing_at) FROM folders GROUP BY 1 ORDER BY 1").await?);
    show(o, "사진: 상태별 (status | 수)", &q("SELECT status, count(*) FROM assets GROUP BY 1 ORDER BY 2 DESC").await?);
    show(o, "사진: 소스별 보이는 것 (key | asset_vis 수 | map_points 수)", &q("SELECT v.source_key, count(*), (SELECT count(*) FROM map_points m WHERE m.source_key = v.source_key) FROM asset_vis v GROUP BY 1 ORDER BY 1").await?);
    show(o, "작업: (job_type | status | 수)", &q("SELECT job_type, status, count(*) FROM jobs GROUP BY 1,2 ORDER BY 1,2").await?);
    // 썸네일이 늦게 뜰 때: 지금 밀린 일, 미뤄진 일과 그 까닭, 처리 속도
    show(o, "썸네일 만들기: 대기 (화면용? | 지금 할 것 | 미뤄 둔 것 | 가장 늦게 미뤄진 시각)", &q(
        "SELECT priority >= 10, count(*) FILTER (WHERE next_attempt_at <= now()), count(*) FILTER (WHERE next_attempt_at > now()), max(next_attempt_at) \
         FROM jobs WHERE job_type = 'derive' AND status = 'queued' GROUP BY 1 ORDER BY 1 DESC").await?);
    show(o, "썸네일 만들기: 미뤄진 까닭 (error_code | 요약 | 수)", &q(
        "SELECT coalesce(error_code, '-'), coalesce(error_summary, '-'), count(*) FROM jobs WHERE job_type IN ('derive', 'placeholder') \
         AND ((status = 'queued' AND next_attempt_at > now()) OR status = 'failed') GROUP BY 1,2 ORDER BY 3 DESC LIMIT 8").await?);
    show(o, "지금 도는 작업 (job_type | 순위 | 몇 초째)", &q(
        "SELECT job_type, priority, round(extract(epoch FROM now() - started_at))::bigint FROM jobs WHERE status = 'running' ORDER BY started_at LIMIT 12").await?);
    show(o, "썸네일 만든 수 (최근 10분 | 최근 1시간) · 만들기 실패한 파생 (최근 1일)", &q(
        "SELECT (SELECT count(*) FROM derivatives WHERE derivative_type = 'thumb' AND target_width = 480 AND status = 'ready' AND updated_at > now() - interval '10 minutes'), \
                (SELECT count(*) FROM derivatives WHERE derivative_type = 'thumb' AND target_width = 480 AND status = 'ready' AND updated_at > now() - interval '1 hour'), \
                (SELECT count(*) FROM derivatives WHERE status = 'failed' AND updated_at > now() - interval '1 day')").await?);
    show(o, "썸네일 아직 없는 사진 (media_type | status | 수)", &q(
        "SELECT a.media_type, a.status, count(*) FROM assets a WHERE a.status = 'processing' GROUP BY 1,2 ORDER BY 3 DESC").await?);
    show(o, "마이그레이션 (마지막 3개)", &q("SELECT version, applied_at FROM schema_migrations ORDER BY version DESC LIMIT 3").await?);
    let stale = st.authz_list_max_stale_seconds;
    let users = conn
        .q(
            "SELECT u.id, u.dsm_account, u.is_admin, u.last_login_at, \
                (SELECT count(*) FROM sessions s WHERE s.user_id = u.id AND s.revoked_at IS NULL AND s.expires_at > now()), \
                (SELECT count(*) FILTER (WHERE allowed) FROM user_folder_access a WHERE a.user_id = u.id), \
                (SELECT count(*) FILTER (WHERE NOT allowed) FROM user_folder_access a WHERE a.user_id = u.id), \
                (SELECT count(*) FROM user_folder_access a WHERE a.user_id = u.id AND a.allowed AND a.checked_at > now() - make_interval(secs => %s::float8)), \
                (SELECT count(*) FROM asset_vis v JOIN user_folder_access a ON a.folder_id = v.folder_id AND a.user_id = u.id AND a.allowed \
                    AND a.checked_at > now() - make_interval(secs => %s::float8)), \
                (SELECT count(*) FROM folders f WHERE EXISTS (SELECT 1 FROM asset_vis v WHERE v.folder_id = f.id) \
                    AND NOT EXISTS (SELECT 1 FROM user_folder_access a WHERE a.folder_id = f.id AND a.user_id = u.id \
                    AND a.checked_at > now() - make_interval(secs => %s::float8))) \
             FROM users u ORDER BY u.last_login_at DESC NULLS LAST LIMIT 10",
            crate::args![stale, stale, stale],
        )
        .await?;
    w!(o, "\n[사용자] (id | 계정 | 관리자 | 마지막 로그인 | 살아있는 세션 | 허용 폴더 | 거부 폴더 | 유효한 허용 | 타임라인에 보일 사진 | 사진 있는데 판정 없는 폴더)");
    for r in &users {
        w!(o, 
            "  {} | {} | {} | {} | {} | {} | {} | {} | {} | {}",
            r.i64(0), r.s(1), r.bool(2), r.ots(3).map(|t| t.to_rfc3339()).unwrap_or("-".into()), r.i64(4), r.i64(5), r.i64(6), r.i64(7), r.i64(8), r.i64(9)
        );
        let acct = r.s(1);
        for s in &st.sources {
            let ok = match s.type_.as_str() {
                "shared" => !s.dsm_path.is_empty(),
                "home" => !s.dsm_path.is_empty() && s.owner().as_deref() == Some(acct.as_str()),
                _ => !s.dsm_path.is_empty(),
            };
            let note = if s.type_ == "homes" && s.flat { format!(" (개인 사진: users/{acct})") } else if s.type_ == "homes" { format!(" (개인 사진: homes/{acct}/{HOMES_PHOTO_DIR})") } else { String::new() };
            w!(o, "      소스 {} → {}{note}", s.key, if ok { "볼 수 있음" } else { "제외(DSM 경로 없음 또는 다른 사람 것)" });
        }
    }
    w!(o, "\n[최근 폴더 판정 10개] (user | folder | 소스 | 경로 | 허용 | 확인 시각)");
    for r in conn
        .q(
            "SELECT a.user_id, a.folder_id, f.source_key, f.relative_path, a.allowed, a.checked_at FROM user_folder_access a \
             JOIN folders f ON f.id = a.folder_id ORDER BY a.checked_at DESC LIMIT 10",
            crate::args![],
        )
        .await?
    {
        w!(o, "  {} | {} | {} | {} | {} | {}", r.i64(0), r.i64(1), r.s(2), r.s(3), r.bool(4), r.ts(5).to_rfc3339());
    }
    clip_report(o, st, &conn).await?;
    resource_report(o, st);
    // 가장 최근에 로그인한 세션의 DSM 자격으로 각 소스 맨 위 폴더를 실제로 물어본다 (File Station 목록 권한).
    w!(o, "\n[DSM 실제 확인] (최근 세션으로 각 소스 맨 위 폴더 권한을 묻는다)");
    let dsm = crate::dsm::create_client(st, pool);
    let vault = crate::sessions::Vault::new(&st.session_secret).ok();
    let row = conn
        .q1(
            "SELECT s.dsm_credentials, u.dsm_account FROM sessions s JOIN users u ON u.id = s.user_id \
             WHERE s.revoked_at IS NULL AND s.expires_at > now() ORDER BY s.last_seen_at DESC LIMIT 1",
            crate::args![],
        )
        .await?;
    let picked: Option<Result<(crate::dsm::DsmCredentials, String), String>> = match (me, row, vault) {
        (Some((c, a, _)), _, _) => Some(Ok((c, a))),
        (None, None, _) => None,
        (None, _, None) => Some(Err("세션 비밀값을 읽지 못했다 (secrets/session_secret)".into())),
        (None, Some(r), Some(v)) => {
            let blob = match r.v(0) {
                db::Val::Bytes(b) => b,
                _ => Vec::new(),
            };
            let acct = r.s(1);
            Some(v.open(&blob).map(|c| (c, acct.clone())).ok_or(format!("{acct} 세션의 DSM 자격을 풀지 못했다 (session_secret 이 로그인했을 때와 다름)")))
        }
    };
    match picked {
        None => w!(o, "  살아있는 세션이 없다 (먼저 앱에 로그인)"),
        Some(Err(e)) => w!(o, "  {e}"),
        Some(Ok((c, acct))) => {
            for src in &st.sources {
                let path = if src.type_ == "homes" { format!("/home/{HOMES_PHOTO_DIR}") } else { crate::authz::dsm_folder_path(src, "") };
                let r = dsm.check_folder(&c, &path).await;
                w!(o, "  계정 {acct} · 소스 {} · DSM 경로 {path} → {r:?}", src.key);
            }
        }
    }
    Ok(std::mem::take(o))
}

/// 앱의 진단 정보 저장에 넣을 부분 (클립·잠금·메모리·화면 작업)
pub async fn resources_text(st: &config::Settings, conn: &db::Db) -> anyhow::Result<String> {
    let mut o = String::new();
    clip_report(&mut o, st, conn).await?;
    resource_report(&mut o, st);
    Ok(o)
}

/// 그리드 미리 재생 클립: 켜짐 여부, 만든 수·실패 수, 최근 실패 까닭, 클립 작업 상태
async fn clip_report(o: &mut String, st: &config::Settings, conn: &db::Db) -> anyhow::Result<()> {
    w!(o, "\n[그리드 미리 재생 클립] GRID_CLIPS={} FFMPEG_PARALLEL={}", if st.grid_clips { "켜짐" } else { "꺼짐" }, crate::proc::ffmpeg_parallel());
    if let Some(r) = conn
        .q1(
            "SELECT count(*) FILTER (WHERE media_type = 'video'), count(*) FILTER (WHERE media_type = 'image' AND motion_status = 'supported') \
             FROM assets WHERE status = 'active'",
            crate::args![],
        )
        .await?
    {
        w!(o, "  대상: 동영상 {}개 · 라이브/모션 포토 {}개", r.i64(0), r.i64(1));
    }
    let root = std::path::Path::new(&st.derivative_root).join("clip");
    let (mut made, mut failed, mut fails) = (0usize, 0usize, Vec::<(std::time::SystemTime, std::path::PathBuf)>::new());
    if let Ok(d1) = std::fs::read_dir(&root) {
        for a in d1.flatten() {
            let Ok(d2) = std::fs::read_dir(a.path()) else { continue };
            for b in d2.flatten() {
                let Ok(d3) = std::fs::read_dir(b.path()) else { continue };
                for f in d3.flatten() {
                    let n = f.file_name();
                    let n = n.to_string_lossy();
                    if n.ends_with(".mp4") {
                        made += 1;
                    } else if n.ends_with(".mp4.fail") {
                        failed += 1;
                        if let Ok(m) = f.metadata().and_then(|m| m.modified()) {
                            fails.push((m, f.path()));
                        }
                    }
                }
            }
        }
    } else {
        w!(o, "  클립 폴더 없음: {}", root.display());
    }
    w!(o, "  클립 파일: 만든 것 {made}개 · 실패 표시 {failed}개 (실패 표시가 있으면 다시 만들지 않고 원본으로 재생한다)");
    fails.sort_by(|a, b| b.0.cmp(&a.0));
    for (t, p) in fails.iter().take(8) {
        let why = std::fs::read_to_string(p).unwrap_or_default();
        let when = chrono::DateTime::<chrono::Utc>::from(*t).to_rfc3339();
        w!(o, "    {when} {}", if why.trim().is_empty() { "(까닭 기록 없음: 0.57.2 이전에 생긴 표시)".to_string() } else { why.trim().chars().take(300).collect() });
    }
    for r in conn.q("SELECT status, count(*), max(coalesce(finished_at, created_at)) FROM jobs WHERE job_type = 'clip' GROUP BY 1 ORDER BY 1", crate::args![]).await? {
        w!(o, "  클립 작업 {}: {}개 (마지막 {})", r.s(0), r.i64(1), r.ts(2).to_rfc3339());
    }
    Ok(())
}

/// ffmpeg 잠금 자가 점검(api 쪽, 지금 잰다), api·worker 메모리(cgroup 최고값·OOM), 화면 작업 통계(worker 상태 파일)
fn resource_report(o: &mut String, st: &config::Settings) {
    let (ok, detail) = crate::proc::lock_selftest();
    w!(o, "\n[ffmpeg 잠금] {} {detail}", if ok { "OK" } else { "문제" });
    w!(o, "  FFMPEG_PARALLEL={} FFMPEG_INTERACTIVE_RESERVE={} FFMPEG_LOCK_STRICT={}", crate::proc::ffmpeg_parallel(), crate::proc::ffmpeg_reserve(), std::env::var("FFMPEG_LOCK_STRICT").unwrap_or_else(|_| "0".into()));
    w!(o, "  api ffmpeg: {}", crate::worker::status::ffmpeg_stats());
    w!(o, "\n[메모리] (컨테이너 cgroup 기준. peak 는 컨테이너가 시작된 뒤 가장 높았던 값, oom_kill 은 메모리 한도로 죽은 프로세스 수)");
    w!(o, "  api: {}", crate::worker::status::cgroup_memory());
    match std::fs::read_to_string(crate::worker::status::path(&st.derivative_root)) {
        Ok(t) => match serde_json::from_str::<serde_json::Value>(&t) {
            Ok(v) => {
                w!(o, "  worker ({} 기록, {}): rss {}MB · 최고 {}MB · cgroup {}", v["at"].as_str().unwrap_or("?"), v["version"].as_str().unwrap_or("?"), v["rss_mb"], v["hwm_mb"], v["cgroup"]);
                w!(o, "\n[worker 화면 작업] (디코딩 예산 {})", v["budget"]);
                let d = &v["interactive_decode"];
                let n = d["n"].as_u64().unwrap_or(0);
                let over = d["over_reserve"].as_u64().unwrap_or(0);
                let pct = if n > 0 { over as f64 * 100.0 / n as f64 } else { 0.0 };
                w!(o, "  화면 디코딩 {n}건 · 예약보다 큰 것 {over}건 ({pct:.1}%) · 가장 큰 것 {}MB · 가장 긴 기다림 {}ms", d["mb_max"], d["wait_max_ms"]);
                w!(o, "  기다린 시간 (0.05초 미만 / 0.5초 / 2초 / 10초 / 그 이상): 전체 {} · 예약보다 큰 것만 {}", d["wait_hist"], d["over_wait_hist"]);
                w!(o, "  worker ffmpeg: {}", v["ffmpeg"]);
                w!(o, "  worker 잠금 점검: {}", v["ffmpeg_lock"]);
            }
            Err(e) => w!(o, "  worker 상태 파일을 읽지 못함: {e}"),
        },
        Err(_) => w!(o, "  worker 상태 파일 없음 (worker 가 0.57.2 이상이고 작업을 한 번이라도 처리하면 생긴다)"),
    }
}
