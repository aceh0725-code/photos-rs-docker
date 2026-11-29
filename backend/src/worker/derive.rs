//! 파생 이미지(썸네일/프리뷰/포스터) 생성 (예전 worker/derive.py).
//!
//! - 자산 하나당 derive 작업 하나. 원본은 한 번만 디코딩해서 필요한 규격을 모두 만든다.
//! - 규격별 중복 방지: derivatives.cache_key UNIQUE 행을 claim 한 워커만 그 파일을 만든다.
//! - 파일은 같은 디렉터리의 임시 파일에 쓴 뒤 rename 한다.
//! - 작은 이미지가 모두 준비되면 assets.status 를 active 로 올린다 (타임라인에 노출).
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::json;
use uuid::Uuid;

use super::{full_path, mtime_ns, placeholder, sync, JobErr};
use crate::config::Settings;
use crate::db::{Db, RowExt};
use crate::derivatives as dv;
use crate::imaging::{self, ImgError, Rgb};
use crate::jobs::{self, Enq};
use crate::records_state;

const CLAIM_STALE_SECONDS: f64 = 600.0;
const BUSY_RETRY_SECONDS: f64 = 5.0;
pub const THUMB: &str = "thumb";
pub const LARGE: &str = "large";
const THUMB_SOURCE_SIZE: i64 = 480;

fn img_err(e: ImgError) -> anyhow::Error {
    match e {
        ImgError::Media(s) => JobErr::Media(s).into(),
        ImgError::Io(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied) => e.into(),
        ImgError::Io(e) => JobErr::Transient(e.raw_os_error().map(errno_name).unwrap_or("io_error").into()).into(),
    }
}

fn errno_name(n: i32) -> &'static str {
    match n {
        libc::EIO => "EIO",
        libc::ENOSPC => "ENOSPC",
        libc::EACCES => "EACCES",
        libc::ENOENT => "ENOENT",
        libc::ESTALE => "ESTALE",
        libc::ETIMEDOUT => "ETIMEDOUT",
        libc::EROFS => "EROFS",
        libc::EDQUOT => "EDQUOT",
        _ => "io_error",
    }
}

/// 160 이 비어 있고 480 파일은 이미 있으면 그 작은 파일에서 줄여 만든다 (NAS 읽기 없음)
async fn thumb_source(conn: &Db, settings: &Settings, source_key: &str, rel: &str, mtime: i64, size: i64, ino: Option<i64>, todo: &[(dv::Spec, String)]) -> anyhow::Result<Option<(Rgb, Option<Vec<u8>>)>> {
    if todo.is_empty() || todo.iter().any(|(s, _)| s.size >= THUMB_SOURCE_SIZE) {
        return Ok(None);
    }
    let Some(spec) = dv::IMAGE_SPECS.iter().find(|s| s.type_ == "thumb" && s.size == THUMB_SOURCE_SIZE) else { return Ok(None) };
    let key = dv::cache_key(source_key, ino, rel, size, mtime, spec);
    let row = conn.q1("SELECT status, storage_path FROM derivatives WHERE cache_key = %s", crate::args![key]).await?;
    let path = row.filter(|r| r.s(0) == "ready").and_then(|r| dv::resolve_cache_path(&settings.derivative_root, &r.s(1)));
    let Some(path) = path.filter(|p| Path::new(p).is_file()) else { return Ok(None) };
    Ok(tokio::task::spawn_blocking(move || imaging::decode_file(&path).ok()).await?)
}

fn open_video_frame(path: &Path, duration: Option<f64>, timeout: f64) -> anyhow::Result<(Rgb, Option<Vec<u8>>)> {
    let seek = match duration {
        Some(d) if d > 0.0 => (d / 2.0).min(1.0),
        _ => 0.0,
    };
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-v", "error", "-ss", &format!("{seek:.3}"), "-i"]);
    c.arg(path);
    c.args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "mjpeg", "-q:v", "2", "pipe:1"]);
    let o = match crate::proc::run(c, Duration::from_secs_f64(timeout.max(0.1))) {
        Ok(o) => o,
        Err(e) => return Err(JobErr::Tool(e.to_string()).into()),
    };
    if o.code != 0 || o.stdout.is_empty() {
        return Err(JobErr::Media("no_frame".into()).into());
    }
    imaging::decode_mem(&o.stdout).map_err(|_| JobErr::Media("bad_frame".into()).into())
}

pub fn write_atomic(root: &str, relpath: &str, data: &[u8]) -> std::io::Result<()> {
    let dest = Path::new(root).join(relpath);
    let dir = dest.parent().unwrap_or(Path::new(root));
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::Builder::new().prefix(".tmp-").tempfile_in(dir)?;
    tmp.write_all(data)?;
    tmp.flush()?;
    std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o644))?;
    tmp.persist(&dest).map_err(|e| e.error)?;
    Ok(())
}

async fn ready_on_disk(conn: &Db, root: &str, key: &str) -> anyhow::Result<bool> {
    let Some(row) = conn.q1("SELECT status, storage_path FROM derivatives WHERE cache_key = %s", crate::args![key]).await? else { return Ok(false) };
    if row.s(0) != "ready" {
        return Ok(false);
    }
    if Path::new(root).join(row.s(1)).exists() {
        return Ok(true);
    }
    conn.exec("UPDATE derivatives SET status = 'queued', updated_at = now() WHERE cache_key = %s", crate::args![key]).await?;
    Ok(false)
}

async fn claim(conn: &Db, key: &str, spec: &dv::Spec) -> anyhow::Result<bool> {
    conn.exec(
        "INSERT INTO derivatives (cache_key, derivative_type, target_width, target_height, transform_version, storage_path) \
         VALUES (%s, %s, %s, %s, %s, %s) ON CONFLICT (cache_key) DO NOTHING",
        crate::args![key, spec.type_, spec.size, spec.size, dv::TRANSFORM_VERSION, dv::storage_relpath(key, spec)],
    )
    .await?;
    let row = conn
        .q1(
            "UPDATE derivatives SET status = 'processing', error_code = NULL, updated_at = now() \
             WHERE cache_key = %s AND (status IN ('queued', 'failed') \
             OR (status = 'processing' AND updated_at < now() - make_interval(secs => %s::float8))) RETURNING id",
            crate::args![key, CLAIM_STALE_SECONDS],
        )
        .await?;
    Ok(row.is_some())
}

async fn release(conn: &Db, keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let _ = conn
        .exec("UPDATE derivatives SET status = 'queued', updated_at = now() WHERE cache_key = ANY(%s) AND status = 'processing'", crate::args![keys.to_vec()])
        .await;
}

/// 이 작업이 만들 규격. 사진은 작은 이미지와 큰 이미지를 따로, 동영상은 한 번에 모두.
pub fn specs_for(kind: &str, part: &str) -> Vec<dv::Spec> {
    let Some(specs) = dv::specs(kind) else { return vec![] };
    if kind == "video" {
        return if part == THUMB { specs.to_vec() } else { vec![] };
    }
    specs.iter().filter(|s| (s.type_ == "thumb") == (part == THUMB)).copied().collect()
}

fn is_heif_name(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase();
    l.ends_with(".heic") || l.ends_with(".heif") || l.ends_with(".hif")
}

pub fn parse_asset_id(v: Option<String>) -> Result<Uuid, JobErr> {
    v.as_deref().and_then(|s| Uuid::parse_str(s.trim()).ok()).ok_or_else(|| JobErr::Bad("invalid asset id".into()))
}

pub async fn derive_asset(conn: &mut Db, settings: &Settings, asset_id: Uuid, part: &str, trace: Option<String>) -> anyhow::Result<&'static str> {
    let Some(row) = conn
        .q1(
            "SELECT a.source_key, a.relative_path, a.media_type, a.file_size, a.mtime_ns, a.file_ino, a.status, m.duration_seconds \
             FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE a.id = %s",
            crate::args![asset_id],
        )
        .await?
    else {
        return Ok("skipped");
    };
    let (source_key, rel, kind, size, mtime, ino, status, duration) = (row.s(0), row.s(1), row.s(2), row.i64(3), row.i64(4), row.oi64(5), row.s(6), row.of64(7));
    if !(status == "processing" || status == "active") || dv::specs(&kind).is_none() {
        return Ok("skipped");
    }
    let mut todo: Vec<(dv::Spec, String)> = Vec::new();
    let mut busy = 0;
    let mut want = specs_for(&kind, part);
    // HEIC 는 디코딩이 가장 비싸다 (12MP 한 장에 1초 남짓). 작은 이미지를 만들 때 한 번 디코딩한 것으로
    // 큰 이미지(mid·preview)까지 같이 만들어 두 번 디코딩하지 않는다. JPEG 은 줄여 디코딩이 싸서 따로 둔다.
    if part == THUMB && kind == "image" && is_heif_name(&rel) {
        want.extend(specs_for(&kind, LARGE));
    }
    for spec in want {
        let key = dv::cache_key(&source_key, ino, &rel, size, mtime, &spec);
        if ready_on_disk(conn, &settings.derivative_root, &key).await? {
            continue;
        }
        if claim(conn, &key, &spec).await? {
            todo.push((spec, key));
        } else if (spec.type_ == "thumb") == (part == THUMB) || kind == "video" {
            // 덤으로 붙인 큰 이미지를 다른 작업이 만드는 중이면 기다리지 않는다
            busy += 1;
        }
    }
    let claimed: Vec<String> = todo.iter().map(|t| t.1.clone()).collect();
    if !todo.is_empty() {
        match render_all(conn, settings, asset_id, &source_key, &rel, &kind, size, mtime, duration, &todo, part, trace.as_deref(), ino).await {
            Ok("active") => {}
            Ok(other) => return Ok(other),
            Err(e) => {
                if let Some(JobErr::Media(reason)) = e.downcast_ref::<JobErr>() {
                    let reason: String = reason.chars().take(100).collect();
                    conn.exec(
                        "UPDATE derivatives SET status = 'failed', error_code = %s, updated_at = now() WHERE cache_key = ANY(%s) AND status = 'processing'",
                        crate::args![reason.clone(), claimed],
                    )
                    .await?;
                    if part == THUMB {
                        conn.exec(
                            "UPDATE assets SET status = 'error', updated_at = now() WHERE id = %s AND status IN ('processing', 'active') AND file_size = %s AND mtime_ns = %s",
                            crate::args![asset_id, size, mtime],
                        )
                        .await?;
                    }
                    tracing::warn!("derivative failed asset={asset_id} reason={reason} trace_id={}", trace.as_deref().unwrap_or("None"));
                    return Ok("error");
                }
                release(conn, &claimed).await;
                return Err(e);
            }
        }
    }
    if busy > 0 {
        return Err(JobErr::Defer(BUSY_RETRY_SECONDS).into());
    }
    if part != THUMB {
        return Ok("active");
    }
    conn.exec(
        "UPDATE assets SET status = 'active', updated_at = now() WHERE id = %s AND status = 'processing' AND file_size = %s AND mtime_ns = %s",
        crate::args![asset_id, size, mtime],
    )
    .await?;
    records_state::note_added(conn, asset_id, &settings.app_timezone).await;
    if settings.grid_clips {
        let r = conn.q1("SELECT media_type = 'video' OR motion_status = 'supported' FROM assets WHERE id = %s", crate::args![asset_id]).await;
        match r {
            Ok(Some(r)) if r.bool(0) => {
                let e = jobs::enqueue(
                    conn,
                    "clip",
                    &format!("clip:{asset_id}"),
                    json!({"asset_id": asset_id.to_string()}),
                    Enq { priority: -9, requeue_running: false, notify: false, ..Default::default() },
                )
                .await;
                if e.is_err() {
                    tracing::warn!("clip enqueue failed asset={asset_id}");
                }
            }
            Ok(_) => {}
            Err(_) => tracing::warn!("clip enqueue failed asset={asset_id}"),
        }
    }
    Ok("active")
}

#[allow(clippy::too_many_arguments)]
async fn render_all(
    conn: &mut Db,
    settings: &Settings,
    asset_id: Uuid,
    source_key: &str,
    rel: &str,
    kind: &str,
    size: i64,
    mtime: i64,
    duration: Option<f64>,
    todo: &[(dv::Spec, String)],
    part: &str,
    trace: Option<&str>,
    ino: Option<i64>,
) -> anyhow::Result<&'static str> {
    let Some(source) = settings.source(source_key) else { return Err(JobErr::Bad("unknown source".into()).into()) };
    let keys: Vec<String> = todo.iter().map(|t| t.1.clone()).collect();
    let full = full_path(source, rel)?;
    let t0 = Instant::now();
    let st = match std::fs::symlink_metadata(&full) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ENOTDIR) => {
            release(conn, &keys).await;
            sync::set_status(conn, source_key, rel, "missing", &settings.app_timezone).await?;
            return Ok("missing");
        }
        Err(e) => return Err(e.into()),
    };
    if (st.len() as i64, mtime_ns(&st)) != (size, mtime) {
        release(conn, &keys).await;
        jobs::enqueue_simple(conn, "sync_path", &format!("sync_path:{source_key}:{rel}"), json!({"source_key": source_key, "relative_path": rel})).await?;
        return Ok("stale");
    }
    let small = if part == THUMB { thumb_source(conn, settings, source_key, rel, mtime, size, ino, todo).await? } else { None };
    // 원본을 풀 때는 메모리 예산(budget)에서 어림한 만큼 빌린다. 다 만들 때까지(이 함수 끝) 들고 있는다.
    let mut _mem = None;
    let mut mtrace: Option<(u64, super::budget::MemPlanLog)> = None;
    let (img, icc) = match small {
        Some(x) => x,
        None if kind == "image" => {
            let p = full.to_string_lossy().into_owned();
            let maxp = settings.derive_max_pixels;
            let edge = todo.iter().map(|t| t.0.size).max().unwrap_or(1600) as u32;
            let p2 = p.clone();
            let plan = tokio::task::spawn_blocking(move || imaging::plan_memory(&p2, edge)).await?;
            let est = plan.as_ref().map(|pl| pl.mb).unwrap_or(super::budget::UNKNOWN_MB);
            let g = super::budget::mem(est).await.map_err(|e| {
                tracing::warn!("asset {asset_id}: needs ~{}MB to decode, over DERIVE_MAX_SINGLE_MB={}; skipped", e.mb, e.max);
                JobErr::Media("too_large_for_memory".into())
            })?;
            if super::budget::trace_enabled() {
                let pl = plan.clone();
                mtrace = Some((0, super::budget::MemPlanLog {
                    fmt: pl.as_ref().map(|p| p.fmt).unwrap_or("unknown"),
                    w: pl.as_ref().map(|p| p.w).unwrap_or(0),
                    h: pl.as_ref().map(|p| p.h).unwrap_or(0),
                    est,
                    charged: g.charged(),
                    alone: g.alone,
                    inter: super::budget::is_interactive(),
                }));
            }
            _mem = Some(g);
            let tr = mtrace.is_some();
            let (r, start) = tokio::task::spawn_blocking(move || {
                let start = if tr { super::budget::trace_start() } else { 0 };
                (imaging::open_image(&p, maxp, edge), start)
            })
            .await?;
            if let Some(t) = mtrace.as_mut() {
                t.0 = start;
            }
            r.map_err(img_err)?
        }
        None => {
            let p = full.clone();
            let timeout = settings.derive_timeout_seconds;
            // ffmpeg 가 프레임 한 장을 JPEG 으로 주고 그걸 푼다. ffmpeg 동시 실행 한도는 proc::run 이 지킨다
            // ffmpeg 가 쓸 메모리를 동영상 크기로 어림해 빌린다 (4K 는 400MB 이상)
            let wh = conn.q1("SELECT width, height FROM assets WHERE id = %s", crate::args![asset_id]).await?;
            let est = super::budget::video_mb(wh.as_ref().and_then(|r| r.oi64(0)), wh.as_ref().and_then(|r| r.oi64(1)));
            // 영상은 예산보다 커도 혼자 돌게 해서 처리한다 (영상 썸네일을 포기하지 않는다)
            _mem = Some(super::budget::mem(est.min(super::budget::limits().max_single)).await.map_err(|_| JobErr::Media("too_large_for_memory".into()))?);
            // 화면이 기다리는 작업이면 ffmpeg 도 화면 예약 자리를 쓸 수 있다
            let inter = super::budget::is_interactive();
            tokio::task::spawn_blocking(move || crate::proc::with_ffmpeg_interactive(inter, || open_video_frame(&p, duration, timeout))).await??
        }
    };
    let img = std::sync::Arc::new(img);
    let icc = std::sync::Arc::new(icc);
    let mut out_bytes = 0usize;
    if part == THUMB {
        let i2 = img.clone();
        let data = tokio::task::spawn_blocking(move || placeholder::make(&i2)).await?;
        conn.exec(
            "UPDATE assets SET placeholder = %s WHERE id = %s AND placeholder IS NULL AND file_size = %s AND mtime_ns = %s",
            crate::args![data, asset_id, size, mtime],
        )
        .await?;
    }
    for (spec, key) in todo {
        let (i2, c2, sp) = (img.clone(), icc.clone(), *spec);
        let data = tokio::task::spawn_blocking(move || imaging::render(&i2, (*c2).as_deref(), &sp)).await?;
        out_bytes += data.len();
        let relpath = dv::storage_relpath(key, spec);
        let (root, rp, d2) = (settings.derivative_root.clone(), relpath.clone(), data.len());
        let w = tokio::task::spawn_blocking(move || write_atomic(&root, &rp, &data)).await?;
        if let Err(e) = w {
            return Err(JobErr::Transient(e.raw_os_error().map(errno_name).unwrap_or("write_failed").into()).into());
        }
        conn.exec(
            "UPDATE derivatives SET status = 'ready', file_size = %s, storage_path = %s, error_code = NULL, updated_at = now() WHERE cache_key = %s",
            crate::args![d2 as i64, relpath, key.clone()],
        )
        .await?;
        conn.exec("SELECT pg_notify('derivative_ready', %s)", crate::args![key.clone()]).await?;
    }
    if let Some((start, m)) = mtrace {
        // 어림과 실제(이 작업이 시작한 뒤 프로세스 최고 사용량 - 시작 때 사용량). alone=false 면 다른 작업 몫이 섞여 있다
        let peak = super::budget::trace_peak_mb(start);
        tracing::info!(
            "mem_trace {}",
            json!({"asset_id": asset_id.to_string(), "fmt": m.fmt, "w": m.w, "h": m.h, "est_mb": m.est, "charged_mb": m.charged,
                   "peak_mb": (peak * 10.0).round() / 10.0, "ratio": if m.est > 0 { ((peak / m.est as f64) * 100.0).round() / 100.0 } else { 0.0 },
                   "alone": m.alone, "interactive": m.inter})
        );
    }
    let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if trace.is_some() || total_ms >= 500.0 {
        tracing::info!(
            "derive_timing {}",
            json!({"trace_id": trace, "kind": kind, "part": part, "outputs": todo.len(), "output_bytes": out_bytes, "total_ms": (total_ms * 100.0).round() / 100.0, "outcome": "ready"})
        );
    }
    Ok("active")
}
