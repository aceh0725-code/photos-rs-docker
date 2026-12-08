//! 웹 API 서버 (예전 FastAPI app/api). 화면 파일(web/dist)도 여기서 준다.
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderValue};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use deadpool_postgres::Pool;
use serde_json::json;

use crate::authz::Authorizer;
use crate::config::Settings;
use crate::db;
use crate::dsm::DsmClient;
use crate::sessions::SessionService;
use crate::web::{json_with, set_header, Ctx};

pub mod accounts;
pub mod albums;
pub mod auth_routes;
pub mod cache_status;
pub mod discover;
pub mod env;
pub mod envstats;
pub mod favorites;
pub mod folders;
pub mod fresh;
pub mod geo;
pub mod library;
pub mod links;
pub mod map;
pub mod media;
pub mod thumbs;
pub mod spa;
pub mod exif;
pub mod tags;
pub mod timeline;
pub mod convert;
pub mod delete;
pub mod folder_ops;
pub mod saver;
pub mod discover_home;
pub mod move_ops;
pub mod quota;
pub mod upload;
pub mod upload_links;
pub mod util;
pub mod warm;

pub const POOL_MAX_SIZE: usize = 10;
pub const POOL_TIMEOUT_SECONDS: u64 = 10;
pub const GZIP_MIN_BYTES: usize = 1024;
/// 낮은 레벨: 크기는 조금 더 커도 CPU 를 훨씬 덜 쓴다 (NAS 의 J3455 기준)
pub const GZIP_LEVEL: u32 = 2;
/// 동시에 압축하는 응답 수 (나머지는 순서를 기다린다)
const GZIP_PARALLEL: usize = 2;

pub struct AppState {
    pub settings: Arc<Settings>,
    pub pool: Pool,
    pub sessions: SessionService,
    pub dsm: DsmClient,
    pub authz: Authorizer,
    pub hub: ReadyHub,
    pub http: reqwest::Client,
}

pub type St = Arc<AppState>;

/// 지도 장소 찾기(0.88.9, 앱 0.21.22 와 같게): 검색어만 브라우저가 OpenStreetMap Nominatim 에 직접 보낸다 (쿠키 없이)
const PLACE_SEARCH_ORIGIN: &str = "https://nominatim.openstreetmap.org";

pub fn content_security_policy(map_origins: &[String]) -> String {
    let extra: String = map_origins.iter().map(|o| format!(" {o}")).chain(std::iter::once(format!(" {PLACE_SEARCH_ORIGIN}"))).collect();
    format!(
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; \
         connect-src 'self'{extra}; worker-src 'self' blob:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
    )
}

// ---------------------------------------------------------------- 썸네일 준비 알림

/// 워커가 파일을 저장하면 보내는 Postgres 알림(derivative_ready, cache_key)을 하나의 연결로 듣고, 기다리는 요청을 깨운다.
#[derive(Clone)]
pub struct ReadyHub {
    tx: tokio::sync::broadcast::Sender<String>,
}

pub const READY_CHANNEL: &str = "derivative_ready";

impl ReadyHub {
    pub fn new() -> Self {
        let (tx, _) = tokio::sync::broadcast::channel(1024);
        ReadyHub { tx }
    }
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.tx.subscribe()
    }
    pub fn start(&self, url: String) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            loop {
                match db::listen(&url, &[READY_CHANNEL]).await {
                    Ok((_client, mut rx)) => {
                        while let Some((_ch, payload)) = rx.recv().await {
                            let _ = tx.send(payload);
                        }
                        tracing::warn!("ready listener lost; retrying");
                    }
                    Err(e) => tracing::warn!("ready listener lost ({e}); retrying"),
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
}

impl Default for ReadyHub {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- DSM 세션 유지

async fn keepalive_loop(st: St) {
    let interval = Duration::from_secs_f64(st.settings.dsm_keepalive_seconds);
    // 앱을 쓰는 동안(마지막 사용 후 DSM_KEEPALIVE_ACTIVE_MINUTES 분, 기본 20)만 DSM 에 알린다.
    // 아무도 안 쓸 때 2분마다 DSM 을 부르면 NAS 디스크가 잠들지 못한다. 0 이면 예전처럼 로그인된 모든 세션을 계속 유지한다.
    let active_min: f64 = std::env::var("DSM_KEEPALIVE_ACTIVE_MINUTES").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(20.0);
    let window: f64 = if active_min > 0.0 { active_min * 60.0 } else { st.settings.session_idle_seconds as f64 };
    loop {
        tokio::time::sleep(interval).await;
        if active_min > 0.0 && !library::active_within(window as i64) {
            continue;
        }
        let rows = match db::get(&st.pool).await {
            Ok(conn) => conn
                .q(
                    "SELECT token_hash, dsm_credentials FROM sessions WHERE revoked_at IS NULL AND expires_at > now() \
                     AND last_seen_at > now() - make_interval(secs => %s::float8)",
                    crate::args![window],
                )
                .await
                .map_err(anyhow::Error::from),
            Err(e) => Err(e.into()),
        };
        let rows = match rows {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("keepalive skipped ({e})");
                continue;
            }
        };
        let mut expired: Vec<Vec<u8>> = Vec::new();
        for r in rows {
            use crate::db::RowExt;
            let th = r.obytes(0).unwrap_or_default();
            let Some(sealed) = r.obytes(1) else { continue };
            let Some(creds) = st.sessions.open_credentials(&sealed) else { continue };
            match st.dsm.keepalive(&creds).await {
                Ok(true) => {}
                Ok(false) => expired.push(th),
                Err(e) => tracing::warn!("keepalive failed ({})", e.kind_name()),
            }
        }
        if !expired.is_empty() {
            tracing::info!("dsm sessions ended by DSM: {} (app sessions revoked)", expired.len());
            if let Ok(conn) = db::get(&st.pool).await {
                for th in expired {
                    if let Err(e) = st.sessions.revoke(&conn, &th).await {
                        tracing::warn!("keepalive revoke failed ({e})");
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 미들웨어

fn accepts_gzip(req_headers: &axum::http::HeaderMap) -> bool {
    req_headers.get(header::ACCEPT_ENCODING).map(|v| v.as_bytes().windows(4).any(|w| w == b"gzip")).unwrap_or(false)
}

async fn security_headers(csp: Arc<String>, req: Request, next: Next) -> Response {
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    let defaults: [(&str, &str); 5] = [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
        ("content-security-policy", csp.as_str()),
        ("x-frame-options", "DENY"),
    ];
    for (k, v) in defaults {
        if !h.contains_key(k) {
            if let Ok(v) = HeaderValue::from_str(v) {
                h.insert(k, v);
            }
        }
    }
    r
}

fn gzip_bytes(bytes: &[u8], level: u32) -> Vec<u8> {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::with_capacity(bytes.len() / 3), flate2::Compression::new(level));
    let _ = enc.write_all(bytes);
    enc.finish().unwrap_or_default()
}

/// JSON 응답만 압축한다 (사진·동영상은 이미 압축되어 있고, 부분 요청을 깨지 않게 손대지 않는다).
async fn gzip_json(req: Request, next: Next) -> Response {
    let gz = accepts_gzip(req.headers());
    let r = next.run(req).await;
    let is_json = r.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(|v| v.starts_with("application/json")).unwrap_or(false);
    if !is_json || r.headers().contains_key(header::CONTENT_ENCODING) || !gz {
        return r;
    }
    let (mut parts, body) = r.into_parts();
    let bytes = match axum::body::to_bytes(body, usize::MAX).await {
        Ok(b) => b,
        Err(_) => return Response::from_parts(parts, Body::empty()),
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    if bytes.len() < GZIP_MIN_BYTES {
        return Response::from_parts(parts, Body::from(bytes));
    }
    // 압축은 CPU 를 오래 잡으므로 async 실행기 밖(spawn_blocking)에서, 동시에 몇 개까지만 한다
    static SLOTS: std::sync::LazyLock<tokio::sync::Semaphore> = std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(GZIP_PARALLEL));
    let permit = SLOTS.acquire().await.ok();
    let input = bytes.clone();
    let out = match tokio::task::spawn_blocking(move || gzip_bytes(&input, GZIP_LEVEL)).await {
        Ok(o) => o,
        Err(_) => {
            drop(permit);
            return Response::from_parts(parts, Body::from(bytes));
        }
    };
    drop(permit);
    parts.headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    Response::from_parts(parts, Body::from(out))
}

/// 진단 시간 기록 (X-Diag-Trace-Id 를 보낸 요청만 DB 시간까지 잰다)
async fn diagnostic_timing(req: Request, next: Next) -> Response {
    let raw = req.headers().get("x-diag-trace-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let trace_id = if !raw.is_empty() && raw.len() <= 80 && raw.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) { raw } else { String::new() };
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    if path.starts_with("/api/") {
        library::touch();
    }
    let started = Instant::now();
    let metrics = if trace_id.is_empty() { None } else { Some(Arc::new(std::sync::Mutex::new(db::Metrics::default()))) };
    let mut r = db::DIAG.scope(metrics.clone(), next.run(req)).await;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    let media = r.extensions().get::<media::DiagMedia>().cloned();
    let mut parts = vec![format!("app;dur={elapsed:.2}")];
    let m = metrics.as_ref().map(|m| m.lock().map(|g| g.clone()).unwrap_or_default());
    if let Some(m) = &m {
        parts.push(format!("db;dur={:.2}", m.db_ms));
        parts.push(format!("db_pool_wait;dur={:.2}", m.pool_wait_ms));
        parts.push(format!("dbq;desc=\"{} queries\"", m.db_queries));
    }
    if let Some(md) = &media {
        parts.push(format!("media_total;dur={:.2}", md.total_ms));
        parts.push(format!("media_wait;dur={:.2}", md.wait_ms));
        parts.push(format!("media_cycles;desc=\"{} wait cycles\"", md.wait_cycles));
    }
    if !trace_id.is_empty() || media.is_some() {
        let existing = r.headers().get("server-timing").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
        let mut all: Vec<String> = existing.into_iter().collect();
        all.extend(parts);
        set_header(&mut r, "Server-Timing", &all.join(", "));
    }
    if let Some(m) = m {
        set_header(&mut r, "X-Diag-Trace-Id", &trace_id);
        let status = r.status().as_u16();
        let line = json!({
            "trace_id": trace_id, "method": method, "path": path, "status": status,
            "app_ms": crate::util::round_to(elapsed, 2), "db_ms": crate::util::round_to(m.db_ms, 2),
            "db_pool_wait_ms": crate::util::round_to(m.pool_wait_ms, 2), "db_queries": m.db_queries,
            "media_total_ms": media.as_ref().map(|x| crate::util::round_to(x.total_ms, 2)),
            "media_wait_ms": media.as_ref().map(|x| crate::util::round_to(x.wait_ms, 2)),
            "media_wait_cycles": media.as_ref().map(|x| x.wait_cycles),
            "media_outcome": media.as_ref().map(|x| x.outcome.clone()),
            "response_bytes": r.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()),
            "outcome": if status < 400 { "ok" } else { "http_error" },
        });
        tracing::info!("diag_request {}", crate::util::compact(&line));
    }
    r
}

// ---------------------------------------------------------------- 서버

async fn healthz(ctx: Ctx) -> Response {
    let ok = match db::get(&ctx.st.pool).await {
        Ok(c) => c.q("SELECT 1", vec![]).await.is_ok(),
        Err(_) => false,
    };
    if ok {
        json_with(&json!({"status": "ok"}), &[("Cache-Control", "no-store")])
    } else {
        let mut r = json_with(&json!({"status": "unavailable"}), &[("Cache-Control", "no-store")]);
        *r.status_mut() = axum::http::StatusCode::SERVICE_UNAVAILABLE;
        r
    }
}

pub fn router(st: St) -> Router {
    let csp = Arc::new(content_security_policy(&st.settings.map_origins()));
    let web_dist = st.settings.web_dist.clone();
    let api = Router::new()
        .route("/healthz", get(healthz))
        .merge(auth_routes::routes())
        .merge(accounts::routes())
        .merge(timeline::routes())
        .merge(media::routes())
        .merge(thumbs::routes())
        .merge(env::routes())
        .merge(envstats::routes())
        .merge(discover::routes())
        .merge(map::routes())
        .merge(geo::routes())
        .merge(folders::routes())
        .merge(albums::routes())
        .merge(favorites::routes())
        .merge(tags::routes())
        .merge(exif::routes())
        .merge(upload::routes())
        .merge(quota::routes())
        .merge(delete::routes())
        .merge(folder_ops::routes())
        .merge(saver::routes())
        .merge(discover_home::routes())
        .merge(move_ops::routes())
        .merge(convert::routes())
        .merge(links::routes())
        .merge(upload_links::routes())
        .merge(cache_status::routes())
        .merge(library::routes())
        .fallback(move |req: Request| spa::serve(web_dist.clone(), req))
        .method_not_allowed_fallback(|| async { crate::web::ApiError::new(405, "Method Not Allowed") });
    api.layer(middleware::from_fn(diagnostic_timing))
        .layer(middleware::from_fn(gzip_json))
        .layer(middleware::from_fn(move |req, next| security_headers(csp.clone(), req, next)))
        .layer(axum::Extension(st))
}

pub async fn serve(settings: Arc<Settings>, addr: &str) -> anyhow::Result<()> {
    if settings.session_secret.len() < crate::config::MIN_SECRET_LENGTH {
        anyhow::bail!("APP_SESSION_SECRET (32자 이상) 이 필요하다");
    }
    if !settings.web_dist.is_empty() && !std::path::Path::new(&settings.web_dist).join("index.html").is_file() {
        anyhow::bail!("WEB_DIST 에 index.html 이 없다");
    }
    let pool = db::make_pool(&settings.database_url, POOL_MAX_SIZE, Duration::from_secs(POOL_TIMEOUT_SECONDS))?;
    let sessions = SessionService::new(&settings)?;
    let dsm = crate::dsm::create_client(&settings, &pool);
    let authz = Authorizer::new(settings.clone(), sessions.clone(), dsm.clone(), pool.clone());
    let hub = ReadyHub::new();
    hub.start(settings.database_url.clone());
    let http = reqwest::Client::builder().no_proxy().connect_timeout(Duration::from_secs(5)).build()?;
    let st = Arc::new(AppState { settings: settings.clone(), pool, sessions, dsm, authz, hub, http });
    if settings.dsm_keepalive_seconds > 0.0 && st.dsm.is_http() {
        tokio::spawn(keepalive_loop(st.clone()));
    }
    tokio::spawn(discover::run_background(st.clone()));
    tokio::spawn(thumbs::prewarm(st.clone()));
    // 0.54.0~0.54.2 는 목록을 미리 받으면서 라이브러리 전체의 썸네일 만들기를 "지금 보는 것" 순위로 예약했다.
    // 남아 있는 그런 예약은 뒤로 미뤄, 지금 화면의 썸네일이 먼저 만들어지게 한다 (일은 버리지 않는다).
    {
        let st2 = st.clone();
        tokio::spawn(async move {
            if let Ok(conn) = crate::db::get(&st2.pool).await {
                match conn
                    .exec(
                        "UPDATE jobs SET priority = CASE job_type WHEN 'derive' THEN %s ELSE %s END \
                         WHERE status = 'queued' AND job_type IN ('derive', 'placeholder') AND priority >= %s AND created_at < now() - interval '2 minutes'",
                        crate::args![crate::worker::sync::DERIVE_JOB_PRIORITY, crate::worker::placeholder::JOB_PRIORITY, crate::api::media::INTERACTIVE_PRIORITY],
                    )
                    .await
                {
                    Ok(n) if n > 0 => tracing::info!("demoted {n} stale interactive thumbnail jobs"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("demote jobs failed ({e})"),
                }
            }
        });
    }
    let app = router(st);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("api listening on {addr}");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}

#[cfg(test)]
mod gzip_tests {
    use super::*;
    use std::io::Read;

    fn sample() -> Vec<u8> {
        let items: Vec<String> = (0..20000)
            .map(|i| format!(r#"{{"id":"{:032x}","type":"photo","width":4032,"height":3024,"taken_at":"2026-05-03T10:{:02}:{:02}Z","ver":1,"motion":false,"placeholder":null}}"#, i * 7919, i % 60, (i / 60) % 60))
            .collect();
        format!(r#"{{"items":[{}],"next_cursor":null}}"#, items.join(",")).into_bytes()
    }

    #[test]
    fn roundtrip() {
        let raw = sample();
        let gz = gzip_bytes(&raw, GZIP_LEVEL);
        let mut back = Vec::new();
        flate2::read::GzDecoder::new(&gz[..]).read_to_end(&mut back).unwrap();
        assert_eq!(back, raw);
        assert!(gz.len() < raw.len() / 3);
    }

    /// 수치 확인용: cargo test --release gzip_levels -- --ignored --nocapture
    #[test]
    #[ignore]
    fn gzip_levels() {
        let raw = sample();
        for lv in [1u32, 2, 3, 5, 6] {
            let t = std::time::Instant::now();
            let mut n = 0;
            for _ in 0..20 {
                n = gzip_bytes(&raw, lv).len();
            }
            println!("level {lv}: {} -> {} bytes, {:.2} ms/회", raw.len(), n, t.elapsed().as_secs_f64() * 1000.0 / 20.0);
        }
    }
}
