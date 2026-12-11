//! 파생 이미지·원본 전달 (예전 api/media.py). 모든 요청에서 앱 세션과 폴더 권한을 확인한다.
//!
//! - 권한이 없는 자산과 존재하지 않는 자산은 같은 404.
//! - 파생 이미지가 아직 없으면 생성 작업을 높은 우선순위로 등록하고, 워커의 완성 알림을 잠시 기다린다 (없으면 202).
//! - 원본(동영상·사진)은 media 서버(worker 안)에 30초짜리 서명 요청으로 맡긴다. api 는 사진 폴더를 열지 않는다.
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::Path;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value as J};
use uuid::Uuid;

use crate::db::{Db, RowExt};
use crate::derivatives::{self as dv, Spec};
use crate::jobs::{self, Enq};
use crate::sessions::AppSession;
use crate::stream;
use crate::web::*;

pub const BIG_THUMB: i64 = 1080;
pub const INTERACTIVE_PRIORITY: i64 = 10;
const RECHECK_SECONDS: f64 = 4.0;

pub fn routes() -> Router {
    Router::new()
        .route("/api/assets/{asset_id}/thumbnail", get(thumbnail))
        .route("/api/assets/{asset_id}/mid", get(mid))
        .route("/api/assets/{asset_id}/preview", get(preview))
        .route("/api/assets/{asset_id}/video", get(video).head(video))
        .route("/api/assets/{asset_id}/original", get(original).head(original))
        .route("/api/assets/{asset_id}/clip", get(clip).head(clip))
        .route("/api/assets/{asset_id}/motion", get(motion).head(motion))
        .route("/api/assets/{asset_id}/convert", get(convert).head(convert))
        .route("/api/assets/{asset_id}/info", get(info))
        .route("/api/diag/identity", get(diag_identity))
        .route("/api/diag/resources", get(diag_resources))
        .route("/api/diag/video", post(diag_video))
        .route("/api/diag/map", post(diag_map))
}

/// 진단 미들웨어가 읽는 값 (사진 id·파일 이름·경로는 담지 않는다)
#[derive(Clone)]
pub struct DiagMedia {
    pub total_ms: f64,
    pub wait_ms: f64,
    pub wait_cycles: u64,
    pub outcome: String,
}

/// 접근 방식: 로그인 세션 + 폴더 권한 (기본), 앨범(멤버십을 호출자가 확인, 폴더 권한 생략), 공유 링크(세션 없음)
#[derive(Clone, Copy)]
pub struct Access {
    pub public: bool,
    pub check_folder: bool,
}

pub const NORMAL: Access = Access { public: false, check_folder: true };
pub const ALBUM: Access = Access { public: false, check_folder: false };
pub const PUBLIC: Access = Access { public: true, check_folder: false };

#[derive(Clone, Copy)]
pub enum Pick {
    Thumb(i64),
    Mid,
    Large,
}

fn spec_of(kind: &str, ty: &str, size: Option<i64>) -> Spec {
    dv::specs(kind)
        .and_then(|ss| ss.iter().find(|s| s.type_ == ty && size.map(|z| z == s.size).unwrap_or(true)).cloned())
        .unwrap_or_else(|| dv::IMAGE_SPECS[0].clone())
}

pub fn pick_spec(p: Pick, kind: &str) -> Spec {
    match p {
        Pick::Thumb(BIG_THUMB) | Pick::Mid => spec_of(kind, "mid", None),
        // 320 을 달라는 예전 화면·저장된 주소에는 480 을 준다 (320 파일은 더 만들지 않는다)
        Pick::Thumb(320) => spec_of("image", "thumb", Some(480)),
        Pick::Thumb(n) => spec_of("image", "thumb", Some(n)),
        Pick::Large => spec_of(kind, if kind == "video" { "poster" } else { "preview" }, None),
    }
}

pub fn thumb_sizes() -> Vec<i64> {
    let mut v: Vec<i64> = dv::IMAGE_SPECS.iter().filter(|s| s.type_ == "thumb").map(|s| s.size).collect();
    v.push(320);
    v
}

fn valid_trace(t: &str) -> bool {
    !t.is_empty() && t.len() <= 80 && t.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
}

#[derive(Clone)]
pub struct AssetRow {
    pub folder_id: i64,
    pub source_key: String,
    pub rel: String,
    pub kind: String,
    pub size: Option<i64>,
    pub mtime: Option<i64>,
    pub ino: Option<i64>,
    pub status: String,
}

enum Outcome {
    Done(Response),
    Pending(String, AssetRow),
}

async fn session_for(ctx: &Ctx, conn: &Db, acc: Access) -> ApiResult<Option<AppSession>> {
    if acc.public {
        Ok(None)
    } else {
        Ok(Some(ctx.require_session(conn).await?))
    }
}

/// 권한 판정 중 세션이 폐기되었으면(DSM 세션 만료) 401, 아니면 404
pub async fn not_found_for(ctx: &Ctx, acc: Access) -> ApiError {
    if acc.public {
        return ApiError::not_found();
    }
    if let Ok(conn) = ctx.db().await {
        if let Ok(None) = ctx.optional_session(&conn).await {
            return ApiError::new(401, "authentication required");
        }
    }
    ApiError::not_found()
}

/// 폴더 권한 확인 (빠른 판정 → 필요하면 DSM 에 묻기)
pub async fn folder_allowed(ctx: &Ctx, conn: &Db, s: &AppSession, folder_id: i64) -> ApiResult<bool> {
    let st = &ctx.st;
    let authz = st.authz.clone();
    let s2 = s.clone();
    let cb = move |fid: i64| authz.revalidate_folder(s2.clone(), fid);
    let q = st.authz.quick_decision(conn, s, folder_id, Some(&cb)).await;
    match q {
        Some(v) => Ok(v),
        None => Ok(st.authz.resolve(s, folder_id).await?),
    }
}

async fn serve_once(ctx: &Ctx, asset_id: &str, pick: Pick, enqueue: bool, priority: i64, acc: Access) -> ApiResult<Outcome> {
    let Ok(id) = Uuid::parse_str(asset_id) else { return Err(ApiError::not_found()) };
    let (row, allowed) = {
        let conn = ctx.db().await?;
        let session = session_for(ctx, &conn, acc).await?;
        let r = conn
            .q1("SELECT folder_id, source_key, relative_path, media_type, file_size, mtime_ns, file_ino, status FROM assets WHERE id = %s", crate::args![id])
            .await?;
        let Some(r) = r else { return Err(ApiError::not_found()) };
        let row = AssetRow {
            folder_id: r.oi64(0).unwrap_or(0),
            source_key: r.s(1),
            rel: r.s(2),
            kind: r.s(3),
            size: r.oi64(4),
            mtime: r.oi64(5),
            ino: r.oi64(6),
            status: r.s(7),
        };
        let allowed = match (&session, acc.check_folder) {
            (Some(s), true) => {
                let st = &ctx.st;
                let authz = st.authz.clone();
                let s2 = s.clone();
                let cb = move |fid: i64| authz.revalidate_folder(s2.clone(), fid);
                st.authz.quick_decision(&conn, s, row.folder_id, Some(&cb)).await
            }
            _ => Some(true),
        };
        (row, allowed.ok_or(session))
    };
    let allowed = match allowed {
        Ok(v) => v,
        Err(Some(s)) => ctx.st.authz.resolve(&s, row.folder_id).await?,
        Err(None) => true,
    };
    if !allowed {
        return Err(not_found_for(ctx, acc).await);
    }
    let conn = ctx.db().await?;
    deliver(ctx, &conn, asset_id, row, pick, enqueue, priority).await
}

async fn deliver(ctx: &Ctx, conn: &Db, asset_id: &str, row: AssetRow, pick: Pick, enqueue: bool, priority: i64) -> ApiResult<Outcome> {
    let st = &ctx.st;
    if !stream::VISIBLE_STATUSES.contains(&row.status.as_str()) || dv::specs(&row.kind).is_none() || row.size.is_none() || row.mtime.is_none() {
        return Err(ApiError::not_found());
    }
    let spec = pick_spec(pick, &row.kind);
    let key = dv::cache_key(&row.source_key, row.ino, &row.rel, row.size.unwrap(), row.mtime.unwrap(), &spec);
    let etag = format!("\"{key}\"");
    let s = &st.settings;
    let mut headers: Vec<(String, String)> = Vec::new();
    if s.thumb_cache_max_age_seconds <= 0 {
        headers.push(("Cache-Control".into(), "private, no-cache".into()));
        headers.push(("ETag".into(), etag.clone()));
        headers.push(("Vary".into(), "Cookie".into()));
    } else if spec.type_ == "thumb" {
        headers.push(("Cache-Control".into(), format!("private, max-age={}, immutable", s.thumb_cache_max_age_seconds)));
        headers.push(("ETag".into(), etag.clone()));
        // 로그인 쿠키가 다르면(다른 계정, 로그아웃 뒤 재로그인) 브라우저 HTTP 캐시에서 재사용하지 않는다.
        headers.push(("Vary".into(), "Cookie".into()));
    } else {
        headers.push((
            "Cache-Control".into(),
            format!("private, max-age={}, stale-while-revalidate={}", s.thumb_cache_max_age_seconds.min(21600), s.thumb_cache_swr_seconds),
        ));
        headers.push(("ETag".into(), etag.clone()));
        headers.push(("Vary".into(), "Cookie".into()));
    }
    // 메모리에 있는 썸네일은 DB·디스크를 보지 않고 바로 준다 (HDD 가 잠들어 있어도 깨우지 않는다)
    if spec.type_ == "thumb" {
        if let Some(b) = super::thumbs::ram_get(&key) {
            let inm = ctx.header("if-none-match");
            let mut r = if inm.is_some_and(|h| h.trim() == "*" || h.split(',').any(|p| p.trim().trim_start_matches("W/") == etag)) {
                status_only(304)
            } else {
                Response::builder()
                    .status(200)
                    .header("Content-Type", if dv::is_webp(&spec) { "image/webp" } else { "image/jpeg" })
                    .header("Content-Length", b.len())
                    .body(if ctx.is_head() { Body::empty() } else { Body::from(b) })
                    .unwrap()
            };
            for (k, v) in &headers {
                set_header(&mut r, k, v);
            }
            return Ok(Outcome::Done(r));
        }
    }
    let d = conn.q1("SELECT storage_path, status FROM derivatives WHERE cache_key = %s", crate::args![key.clone()]).await?;
    let path = d.as_ref().filter(|r| r.s(1) == "ready").and_then(|r| dv::resolve_cache_path(&s.derivative_root, &r.s(0)));
    let path = path.filter(|p| std::path::Path::new(p).is_file());
    let Some(path) = path else {
        if enqueue {
            let large = spec.type_ != "thumb" && row.kind == "image";
            let mut payload = if large { json!({"asset_id": asset_id, "part": "large"}) } else { json!({"asset_id": asset_id}) };
            if let Some(t) = ctx.header("x-diag-trace-id").filter(|t| valid_trace(t)) {
                payload["diag_trace_id"] = J::String(t);
            }
            let dk = if large { format!("derive_large:{asset_id}") } else { format!("derive:{asset_id}") };
            jobs::enqueue(conn, "derive", &dk, payload, Enq { priority, requeue_running: false, ..Default::default() }).await?;
        }
        return Ok(Outcome::Pending(key, row));
    };
    conn.exec(
        "UPDATE derivatives SET last_accessed_at = now() WHERE cache_key = %s AND \
         (last_accessed_at IS NULL OR last_accessed_at < now() - interval '1 hour')",
        crate::args![key.clone()],
    )
    .await?;
    let inm = ctx.header("if-none-match");
    if let Some(h) = inm {
        if h.trim() == "*" || h.split(',').any(|p| p.trim().trim_start_matches("W/") == etag) {
            let mut r = status_only(304);
            for (k, v) in &headers {
                set_header(&mut r, k, v);
            }
            return Ok(Outcome::Done(r));
        }
    }
    let data = Bytes::from(tokio::fs::read(&path).await.map_err(|_| ApiError::not_found())?);
    if spec.type_ == "thumb" {
        super::thumbs::ram_put(&key, &data, true);
    }
    let mut r = Response::builder()
        .status(200)
        .header("Content-Type", dv::media_type_for(&path))
        .header("Content-Length", data.len())
        .body(if ctx.is_head() { Body::empty() } else { Body::from(data) })
        .unwrap();
    for (k, v) in &headers {
        set_header(&mut r, k, v);
    }
    Ok(Outcome::Done(r))
}

fn processing() -> Response {
    let mut r = json_status(202, &json!({"detail": "processing"}));
    set_header(&mut r, "Retry-After", "1");
    set_header(&mut r, "Cache-Control", "no-store");
    r
}

/// 파생 이미지를 주고, 아직 없으면 완성 알림을 잠시 기다린다
pub async fn serve_waiting(ctx: &Ctx, asset_id: &str, pick: Pick, priority: i64, acc: Access) -> ApiResult {
    let started = Instant::now();
    let trace = ctx.header("x-diag-trace-id").filter(|t| valid_trace(t));
    let mut cycles = 0u64;
    let finish = |mut r: Response, outcome: &str, wait_ms: f64, cycles: u64| -> Response {
        if trace.is_some() {
            r.extensions_mut().insert(DiagMedia {
                total_ms: crate::util::round_to(started.elapsed().as_secs_f64() * 1000.0, 2),
                wait_ms: crate::util::round_to(wait_ms, 2),
                wait_cycles: cycles,
                outcome: outcome.into(),
            });
        }
        r
    };
    let (key, row) = match serve_once(ctx, asset_id, pick, true, priority, acc).await {
        Ok(Outcome::Done(r)) => {
            let o = if r.status().as_u16() < 400 { "ready_initial" } else { "http_error" };
            return Ok(finish(r, o, 0.0, 0));
        }
        Ok(Outcome::Pending(k, row)) => (k, row),
        Err(e) => return Err(e),
    };
    let wait_started = Instant::now();
    let deadline = wait_started + Duration::from_secs_f64(ctx.st.settings.media_wait_seconds.max(0.0));
    loop {
        cycles += 1;
        let mut rx = ctx.st.hub.subscribe(); // 등록한 뒤에 다시 확인한다: 그 사이에 완성되어도 놓치지 않는다
        let again = {
            let conn = ctx.db().await?;
            deliver(ctx, &conn, asset_id, row.clone(), pick, false, priority).await?
        };
        if let Outcome::Done(r) = again {
            let o = if r.status().as_u16() < 400 { "ready_after_wait" } else { "http_error_after_wait" };
            return Ok(finish(r, o, wait_started.elapsed().as_secs_f64() * 1000.0, cycles));
        }
        let now = Instant::now();
        if now >= deadline {
            tracing::warn!("thumbnail not ready after {:.0}s (worker busy or slow disk?)", started.elapsed().as_secs_f64());
            return Ok(finish(processing(), "wait_timeout", wait_started.elapsed().as_secs_f64() * 1000.0, cycles));
        }
        let wait = (deadline - now).min(Duration::from_secs_f64(RECHECK_SECONDS));
        let _ = tokio::time::timeout(wait, async {
            loop {
                match rx.recv().await {
                    Ok(k) if k == key => break,
                    Ok(_) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break,
                    Err(_) => {
                        tokio::time::sleep(wait).await;
                        break;
                    }
                }
            }
        })
        .await;
    }
}

pub fn parse_size(ctx: &Ctx) -> ApiResult<i64> {
    let size = ctx.q_int("size", 480)?;
    let sizes = thumb_sizes();
    if size != BIG_THUMB && !sizes.contains(&size) {
        let mut all = sizes.clone();
        all.sort();
        all.push(BIG_THUMB);
        let list: Vec<String> = all.iter().map(|x| x.to_string()).collect();
        return Err(ApiError::new(400, format!("size must be one of [{}]", list.join(", "))));
    }
    Ok(size)
}

pub async fn thumbnail_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    let size = parse_size(ctx)?;
    let v = ctx.q("v").unwrap_or_default();
    serve_waiting(ctx, asset_id, Pick::Thumb(size), INTERACTIVE_PRIORITY + if v.is_empty() { 0 } else { 1 }, acc).await
}

async fn thumbnail(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    thumbnail_with(&ctx, &asset_id, NORMAL).await
}

async fn mid(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    serve_waiting(&ctx, &asset_id, Pick::Mid, INTERACTIVE_PRIORITY + 1, NORMAL).await
}

async fn preview(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    serve_waiting(&ctx, &asset_id, Pick::Large, INTERACTIVE_PRIORITY, NORMAL).await
}

pub async fn mid_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    serve_waiting(ctx, asset_id, Pick::Mid, INTERACTIVE_PRIORITY + 1, acc).await
}

pub async fn preview_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    serve_waiting(ctx, asset_id, Pick::Large, INTERACTIVE_PRIORITY, acc).await
}

// ---------------------------------------------------------------- 원본

/// asset_id 의 행(첫 열이 folder_id)을 읽고 폴더 권한을 확인한다. 권한이 없는 것과 없는 것은 같은 404.
pub async fn authorized_row(ctx: &Ctx, asset_id: &str, sql: &str, acc: Access) -> ApiResult<tokio_postgres::Row> {
    let Ok(id) = Uuid::parse_str(asset_id) else { return Err(stream::not_found("bad_id")) };
    let (row, session, quick) = {
        let conn = ctx.db().await?;
        let session = session_for(ctx, &conn, acc).await?;
        let Some(row) = conn.q1(sql, crate::args![id]).await? else { return Err(stream::not_found("no_row")) };
        let quick = match (&session, acc.check_folder) {
            (Some(s), true) => {
                let st = &ctx.st;
                let authz = st.authz.clone();
                let s2 = s.clone();
                let cb = move |fid: i64| authz.revalidate_folder(s2.clone(), fid);
                st.authz.quick_decision(&conn, s, row.oi64(0).unwrap_or(0), Some(&cb)).await
            }
            _ => Some(true),
        };
        (row, session, quick)
    };
    let allowed = match quick {
        Some(v) => v,
        None => ctx.st.authz.resolve(session.as_ref().unwrap(), row.oi64(0).unwrap_or(0)).await?,
    };
    if !allowed {
        let e = not_found_for(ctx, acc).await;
        let why = if e.status.as_u16() == 404 { "denied" } else { "session" };
        return Err(e.why(why));
    }
    Ok(row)
}

const PASS: [&str; 8] = ["content-length", "content-range", "accept-ranges", "etag", "cache-control", "vary", "x-content-type-options", "content-disposition"];

/// 권한을 확인한 뒤 원본 읽기는 media 서버에 서명한 요청으로 맡긴다
pub async fn via_media(ctx: &Ctx, kind: &str, asset_id: &str, acc: Access) -> ApiResult {
    let s = &ctx.st.settings;
    authorized_row(ctx, asset_id, stream::sql_for(kind), acc).await?;
    let exp = crate::util::now().timestamp() + stream::SIGN_TTL;
    let mut q: Vec<(String, String)> = vec![("exp".into(), exp.to_string()), ("sig".into(), stream::sign(&s.session_secret, kind, asset_id, exp))];
    if ctx.q("dl").as_deref() == Some("1") {
        q.push(("dl".into(), "1".into()));
    }
    if kind == "live" {
        q.push(("target".into(), ctx.q("target").unwrap_or_default()));
        q.push(("part".into(), ctx.q("part").unwrap_or_else(|| "still".into())));
    }
    let qs: String = form_urlencoded::Serializer::new(String::new()).extend_pairs(q.iter()).finish();
    let url = format!("{}/stream/{kind}/{asset_id}?{qs}", s.media_url.trim_end_matches('/'));
    let method = if ctx.is_head() { reqwest::Method::HEAD } else { reqwest::Method::GET };
    let mut req = ctx.st.http.request(method, &url);
    for h in ["range", "if-range", "if-none-match"] {
        if let Some(v) = ctx.header(h) {
            req = req.header(h, v);
        }
    }
    let first = Duration::from_secs(if kind == "live" { 180 } else { 20 });
    let r = match tokio::time::timeout(first, req.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            tracing::warn!("media unreachable kind={kind} asset={asset_id} ({e})");
            return err(502, "media unavailable");
        }
        Err(_) => {
            tracing::warn!("media unreachable kind={kind} asset={asset_id} (timeout)");
            return err(502, "media unavailable");
        }
    };
    let status = r.status().as_u16();
    if status >= 400 && status != 416 {
        let why = r.headers().get("x-media-why").and_then(|v| v.to_str().ok()).unwrap_or("-").to_string();
        if status == 404 {
            return Err(stream::not_found(format!("media:{why}")));
        }
        tracing::warn!("media error kind={kind} asset={asset_id} status={status} why={why}");
        return err(502, "media unavailable");
    }
    let mut b = Response::builder().status(status);
    for k in PASS {
        if let Some(v) = r.headers().get(k) {
            b = b.header(k, v.clone());
        }
    }
    if let Some(ct) = r.headers().get("content-type") {
        b = b.header("content-type", ct.clone());
    }
    if ctx.is_head() || status == 304 || status == 416 {
        return Ok(b.body(Body::empty()).unwrap());
    }
    Ok(b.body(Body::from_stream(r.bytes_stream())).unwrap())
}

fn dl(ctx: &Ctx) -> bool {
    ctx.q("dl").as_deref() == Some("1")
}

pub async fn video_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    if !ctx.st.settings.media_url.is_empty() {
        let r = via_media(ctx, "video", asset_id, acc).await;
        if let Err(e) = &r {
            tracing::warn!("video open failed asset={asset_id} status={} why={} via=media", e.status.as_u16(), e.why.as_deref().unwrap_or("-"));
        }
        return r;
    }
    let row = authorized_row(ctx, asset_id, stream::VIDEO_SQL, acc).await?;
    let t = stream::video_target(&ctx.st.settings, asset_id, &row)?;
    let f = if dl(ctx) { t.filename.clone() } else { None };
    Ok(stream::respond(&ctx.headers, ctx.is_head(), t.file, t.offset, t.length, &t.mime, &t.tag, f.as_deref()))
}

async fn video(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    video_with(&ctx, &asset_id, NORMAL).await
}

pub async fn original_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    if !ctx.st.settings.media_url.is_empty() {
        return via_media(ctx, "original", asset_id, acc).await;
    }
    let row = authorized_row(ctx, asset_id, stream::VIDEO_SQL, acc).await?;
    let t = stream::original_target(&ctx.st.settings, asset_id, &row)?;
    let f = if dl(ctx) { t.filename.clone() } else { None };
    Ok(stream::respond(&ctx.headers, ctx.is_head(), t.file, t.offset, t.length, &t.mime, &t.tag, f.as_deref()))
}

async fn original(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    original_with(&ctx, &asset_id, NORMAL).await
}

pub async fn motion_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    if !ctx.st.settings.media_url.is_empty() {
        let r = via_media(ctx, "motion", asset_id, acc).await;
        if let Err(e) = &r {
            tracing::warn!("motion open failed asset={asset_id} status={} why={} via=media", e.status.as_u16(), e.why.as_deref().unwrap_or("-"));
        }
        return r;
    }
    let row = authorized_row(ctx, asset_id, stream::MOTION_SQL, acc).await?;
    let t = stream::motion_target(&ctx.st.settings, asset_id, &row)?;
    let f = if dl(ctx) { t.filename.clone() } else { None };
    Ok(stream::respond(&ctx.headers, ctx.is_head(), t.file, t.offset, t.length, &t.mime, &t.tag, f.as_deref()))
}

async fn motion(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    motion_with(&ctx, &asset_id, NORMAL).await
}

async fn clip(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    let s = ctx.st.settings.clone();
    if !s.grid_clips {
        return Err(stream::not_found("clips_off"));
    }
    let row = authorized_row(&ctx, &asset_id, stream::VIDEO_SQL, NORMAL).await?;
    if row.s(7) != "active" {
        return Err(stream::not_found("no_clip"));
    }
    let id = Uuid::parse_str(&asset_id).map_err(|_| stream::not_found("bad_id"))?;
    if row.s(3) != "video" {
        let conn = ctx.db().await?;
        let mo = conn.q1("SELECT motion_status FROM assets WHERE id = %s", crate::args![id]).await?;
        if row.s(3) != "image" || mo.and_then(|m| m.os(0)).as_deref() != Some("supported") {
            return Err(stream::not_found("no_clip"));
        }
    }
    let key = crate::worker::clip::key_for(&row.s(1), row.oi64(6), &row.s(2), row.oi64(4).unwrap_or(0), row.oi64(5).unwrap_or(0));
    let path = crate::worker::clip::path_for(&s.derivative_root, &key);
    if let Some(p) = &path {
        if std::path::Path::new(p).is_file() {
            let data = tokio::fs::read(p).await.map_err(|_| stream::not_found("no_clip"))?;
            let mut r = Response::builder()
                .status(200)
                .header("Content-Type", "video/mp4")
                .header("Content-Length", data.len())
                .body(if ctx.is_head() { Body::empty() } else { Body::from(data) })
                .unwrap();
            set_header(&mut r, "Cache-Control", "private, max-age=86400");
            set_header(&mut r, "Vary", "Cookie");
            return Ok(r);
        }
        if !std::path::Path::new(&format!("{p}.fail")).is_file() {
            let conn = ctx.db().await?;
            jobs::enqueue(&conn, "clip", &format!("clip:{asset_id}"), json!({"asset_id": asset_id}), Enq { requeue_running: false, ..Default::default() }).await?;
        }
    }
    Err(stream::not_found("clip_pending"))
}

pub async fn convert_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    let target = ctx.q("target").unwrap_or_default();
    if ctx.method == Method::HEAD {
        let r = authorized_row(ctx, asset_id, stream::MOTION_SQL, acc).await?;
        let parts = crate::media_server::plan(&r, &target)?;
        let mut resp = status_only(200);
        set_header(&mut resp, "X-Live-Parts", &parts.join(","));
        set_header(&mut resp, "Cache-Control", "private, no-cache");
        set_header(&mut resp, "Vary", "Cookie");
        return Ok(resp);
    }
    let res = convert_get(ctx, asset_id, acc, &target).await;
    match res {
        // 0.86.4: HEAD 는 파일을 열지 않고 판단하므로 실제 변환이 실패할 수 있다. 내려받기(dl=1)에서 그러면 404 본문(.json)이
        // 파일로 저장되지 않게 원본으로 보낸다 ("바꿀 수 없으면 원본 그대로"). 원본 쪽이 권한을 다시 확인한다.
        Err(e) if e.status == StatusCode::NOT_FOUND && dl(ctx) => {
            tracing::info!("convert fallback asset={asset_id} why={:?}", e.why);
            Ok(convert_fallback(ctx))
        }
        r => r,
    }
}

/// 같은 자리의 원본(사진) 또는 짝 영상 주소. 앞에 경로가 붙은 프록시 뒤에서도 맞게 상대 주소로 보낸다:
/// /api/assets/{id}/convert → original | motion, /api/s/{token}/convert/{id} → ../original/{id} | ../motion/{id}
fn convert_fallback(ctx: &Ctx) -> Response {
    let what = if ctx.q("part").as_deref() == Some("video") { "motion" } else { "original" };
    let path = ctx.path();
    let loc = match path.rsplit_once("/convert/") {
        Some((_, id)) => format!("../{what}/{id}?dl=1"),
        None => format!("{what}?dl=1"),
    };
    Response::builder().status(302).header("Location", loc).header("Cache-Control", "no-store").body(Body::empty()).unwrap()
}

async fn convert_get(ctx: &Ctx, asset_id: &str, acc: Access, target: &str) -> ApiResult {
    let target = target.to_string();
    if !ctx.st.settings.media_url.is_empty() {
        return via_media(ctx, "live", asset_id, acc).await;
    }
    let r = authorized_row(ctx, asset_id, stream::MOTION_SQL, acc).await?;
    let settings = ctx.st.settings.clone();
    let id = asset_id.to_string();
    let part = ctx.q("part").unwrap_or_else(|| "still".into());
    let res = tokio::task::spawn_blocking(move || crate::media_server::convert(&settings, &id, &r, &target, &part))
        .await
        .map_err(|e| ApiError::from(anyhow::anyhow!(e)))??;
    let (body, mime, _tag, fname) = res;
    let mut resp = Response::builder().status(200).header("Content-Type", mime).body(Body::from(body)).unwrap();
    set_header(&mut resp, "Cache-Control", "private, no-cache");
    if dl(ctx) {
        set_header(&mut resp, "Vary", "Cookie");
        set_header(&mut resp, "Content-Disposition", &stream::content_disposition(&fname));
    }
    Ok(resp)
}

async fn convert(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    convert_with(&ctx, &asset_id, NORMAL).await
}

// ---------------------------------------------------------------- 진단

async fn diag_identity(ctx: Ctx) -> ApiResult {
    {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?;
    }
    let body = crate::auth::LAST_PROBE
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(|| json!({"note": "아직 진단 전입니다. 로그아웃 후 다시 로그인한 다음 이 주소를 다시 열어 주세요"}));
    Ok(json_with(&body, &[("Cache-Control", "no-store")]))
}

/// 0.57.2: 실기기 진단 파일(설정 > 문제 해결 > 진단 정보 저장)에 함께 담는 서버 쪽 상태. 관리자만.
/// 그리드 클립(만든 수·실패 까닭), ffmpeg 잠금 자가 점검, api·worker 메모리(cgroup 최고값·OOM), 화면 작업 통계. 사진 경로는 담지 않는다.
async fn diag_resources(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    if !s.is_admin {
        return Err(ApiError::new(403, "admin only"));
    }
    let text = crate::diag::resources_text(&ctx.st.settings, &conn).await.unwrap_or_else(|e| format!("실패: {e}"));
    Ok(json_with(&json!({"text": text}), &[("Cache-Control", "no-store")]))
}

fn py_str(v: Option<&J>) -> String {
    match v {
        None | Some(J::Null) => "None".into(),
        Some(J::String(s)) => s.clone(),
        Some(J::Bool(b)) => if *b { "True".into() } else { "False".into() },
        Some(J::Number(n)) => n.as_f64().filter(|_| !n.is_i64() && !n.is_u64()).map(crate::util::py_float).unwrap_or_else(|| n.to_string()),
        Some(other) => other.to_string(),
    }
}

fn clean(v: &str) -> String {
    v.chars().take(60).filter(|c| !c.is_control()).collect()
}

async fn diag_video(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    let b: J = serde_json::from_slice(&body).map_err(|_| ApiError::new(400, "bad request"))?;
    let Some(o) = b.as_object() else { return err(400, "bad request") };
    let id = parse_uuid_lenient(&py_str(o.get("id"))).ok_or_else(|| ApiError::new(400, "bad request"))?;
    let conn = ctx.db().await?;
    ctx.require_session(&conn).await?;
    let row = conn
        .q1(
            "SELECT status, data -> 'video' -> 'codec' ->> 'name', data -> 'video' ->> 'pixel_format', \
             data -> 'video' ->> 'color_transfer', data -> 'container' ->> 'brand' FROM video_metadata WHERE asset_id = %s",
            crate::args![id],
        )
        .await?;
    drop(conn);
    let g = |k: &str, d: &str| clean(&o.get(k).map(|v| py_str(Some(v))).unwrap_or_else(|| d.to_string()));
    let step_raw = o.get("step").filter(|v| !v.is_null() && v.as_str() != Some("") && v.as_bool() != Some(false)).map(|v| py_str(Some(v))).unwrap_or_else(|| "fail".into());
    let step = clean(&step_raw);
    let col = |i: usize| row.as_ref().map(|r| r.os(i).unwrap_or_else(|| "None".into())).unwrap_or_else(|| "-".into());
    let ua: String = ctx.header("user-agent").unwrap_or_default().chars().take(120).collect();
    tracing::warn!(
        "video {} asset={} kind={} error_code={} video_width={} ready={} net={} can_play={} codec={} pix={} transfer={} brand={} ua={}",
        if step == "fail" { "playback failed".to_string() } else { format!("diag {step}") },
        id,
        g("kind", "None"),
        g("code", "None"),
        g("w", "None"),
        g("rs", "-"),
        g("ns", "-"),
        g("can", "None"),
        col(1),
        col(2),
        col(3),
        col(4),
        clean(&ua)
    );
    Ok(no_content())
}

async fn diag_map(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    let b: J = serde_json::from_slice(&body).map_err(|_| ApiError::new(400, "bad request"))?;
    let Some(o) = b.as_object() else { return err(400, "bad request") };
    {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?;
    }
    let keys = [
        "frames", "fpsAvg", "medianMs", "p95Ms", "maxMs", "longFrames", "photoReq", "photoAborted", "photoStale", "photoDedup", "photoCache", "photoP50",
        "photoP95", "photoKB", "cellReq", "cellAborted", "cellStale", "cellDedup", "cellCache", "cellP50", "cellP95", "cellKB", "listLagP50",
        "listLagP95", "cells", "dpr", "w", "h", "cores", "mem",
    ];
    let parts: Vec<String> = keys
        .iter()
        .map(|k| {
            let v = match o.get(*k) {
                Some(J::Number(n)) => py_str(Some(&J::Number(n.clone()))),
                _ => "None".into(),
            };
            format!("{k}={v}")
        })
        .collect();
    let ua: String = py_str(o.get("ua")).chars().take(90).filter(|c| !c.is_control()).collect();
    let ua = if o.get("ua").is_none() { String::new() } else { ua };
    tracing::warn!("map probe {} ua={}", parts.join(" "), ua);
    Ok(no_content())
}

// ---------------------------------------------------------------- 상세 정보

pub async fn info_with(ctx: &Ctx, asset_id: &str, acc: Access) -> ApiResult {
    let Ok(id) = Uuid::parse_str(asset_id) else { return Err(ApiError::not_found()) };
    let (row, session, quick) = {
        let conn = ctx.db().await?;
        let session = ctx.require_session(&conn).await?;
        let row = conn
            .q1(
                "SELECT a.folder_id, a.filename, a.relative_path, a.media_type, a.mime_type, a.file_size, a.width, a.height, \
                 a.effective_time, a.status, m.camera_make, m.camera_model, m.lens_model, m.iso, m.aperture, \
                 m.shutter_speed, m.focal_length, m.gps_latitude, m.gps_longitude, m.duration_seconds, \
                 a.motion_status, a.motion_source, a.motion_mime, a.motion_still_us, \
                 (SELECT v.status FROM assets v WHERE v.id = a.motion_asset_id), a.mtime_ns, \
                 vm.status, vm.extractor_version, vm.data, vm.raw_tags, vm.error \
                 FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id LEFT JOIN video_metadata vm ON vm.asset_id = a.id \
                 WHERE a.id = %s",
                crate::args![id],
            )
            .await?;
        let Some(row) = row.filter(|r| stream::VISIBLE_STATUSES.contains(&r.s(9).as_str())) else { return Err(ApiError::not_found()) };
        let quick = if acc.check_folder {
            let st = &ctx.st;
            let authz = st.authz.clone();
            let s2 = session.clone();
            let cb = move |fid: i64| authz.revalidate_folder(s2.clone(), fid);
            st.authz.quick_decision(&conn, &session, row.oi64(0).unwrap_or(0), Some(&cb)).await
        } else {
            Some(true)
        };
        (row, session, quick)
    };
    let allowed = match quick {
        Some(v) => v,
        None => ctx.st.authz.resolve(&session, row.oi64(0).unwrap_or(0)).await?,
    };
    if !allowed {
        return Err(not_found_for(ctx, acc).await);
    }
    let vis = |s: Option<String>| s.map(|x| stream::VISIBLE_STATUSES.contains(&x.as_str())).unwrap_or(false);
    let mut motion = J::Null;
    if row.os(20).as_deref() == Some("supported") && (row.os(21).as_deref() == Some("embedded_range") || vis(row.os(24))) {
        let src = row.os(21);
        motion = json!({
            "available": true,
            "kind": if src.as_deref() == Some("embedded_range") { "motion_photo" } else { "live_photo" },
            "sourceType": src, "mimeType": row.v(22).to_json(), "stillUs": row.v(23).to_json(),
            "playbackUrl": format!("/api/assets/{asset_id}/motion"),
        });
    }
    let rel = row.os(2).unwrap_or_default();
    let folder = rel.rsplit_once('/').map(|(a, _)| a.to_string()).unwrap_or_default();
    let camera: Vec<String> = [row.os(10), row.os(11)].into_iter().flatten().filter(|x| !x.is_empty()).collect();
    let mut body = json!({
        "filename": row.v(1).to_json(), "folder": folder, "folder_id": row.v(0).to_json(), "type": row.v(3).to_json(), "mime": row.v(4).to_json(),
        "size": row.v(5).to_json(), "width": row.v(6).to_json(), "height": row.v(7).to_json(),
        "taken_at": row.ots(8).map(|t| crate::util::py_isoformat(&t)),
        "camera": if camera.is_empty() { J::Null } else { J::String(camera.join(" ")) },
        "lens": row.v(12).to_json(), "iso": row.v(13).to_json(), "aperture": row.v(14).to_json(), "shutter": row.v(15).to_json(), "focal": row.v(16).to_json(),
        "lat": row.v(17).to_json(), "lon": row.v(18).to_json(), "duration": row.v(19).to_json(), "motion": motion,
        "modified_at": row.oi64(25).filter(|v| *v != 0).map(|ns| {
            let t = crate::util::ts_from_epoch(ns as f64 / 1e9);
            crate::util::py_isoformat(&t).replace("+00:00", "Z")
        }),
    });
    if row.os(3).as_deref() == Some("video") {
        let has = row.os(26).is_some();
        body["video"] = json!({
            "status": row.os(26).unwrap_or_else(|| "pending".into()), "extractorVersion": row.v(27).to_json(), "error": row.v(30).to_json(),
            "data": if has { row.v(28).to_json() } else { J::Null }, "rawTags": if has { row.v(29).to_json() } else { J::Null },
        });
        // 기기 정보가 없는 동영상(안드로이드 카메라가 흔히 안 남긴다): 같은 폴더에서 앞뒤 6시간 안에 찍은 사진의 카메라로 추정
        let no_model = body["video"]["data"]["device"]["model"].is_null() && body["video"]["data"]["device"]["display"].is_null();
        if no_model && body["camera"].is_null() {
            if let (Some(fid), Some(t)) = (row.oi64(0), row.ots(8)) {
                if let Ok(conn) = ctx.db().await {
                    let g = conn
                        .q1(
                            "SELECT m.camera_make, m.camera_model, count(*) FROM assets a JOIN asset_metadata m ON m.asset_id = a.id \
                             WHERE a.folder_id = %s AND a.media_type = 'image' AND m.camera_model IS NOT NULL AND m.camera_model <> '' \
                             AND a.effective_time BETWEEN %s - interval '6 hours' AND %s + interval '6 hours' \
                             GROUP BY 1, 2 ORDER BY 3 DESC LIMIT 1",
                            crate::args![fid, t, t],
                        )
                        .await;
                    if let Ok(Some(r)) = g {
                        let (mk, md) = (r.os(0), r.os(1));
                        body["video"]["guess"] = json!({"make": mk, "model": md, "photos": r.oi64(2),
                            "display": crate::worker::vdevice::display(mk.as_deref(), md.as_deref())});
                    }
                }
            }
        }
    }
    let tags: Vec<J> = match ctx.db().await {
        Ok(conn) => conn
            .q(
                "SELECT t.name FROM asset_tags at JOIN tags t ON t.id = at.tag_id WHERE t.user_id = %s AND at.asset_id = %s ORDER BY at.created_at, t.name",
                crate::args![session.user_id, id],
            )
            .await
            .map(|rs| rs.iter().map(|r| r.v(0).to_json()).collect())
            .unwrap_or_else(|e| {
                tracing::warn!("info tags failed ({e})");
                vec![]
            }),
        Err(_) => vec![],
    };
    body["tags"] = J::Array(tags);
    // 0.88.19 (앱 요청): 모델 코드의 판매 이름. 앱·PWA 는 "Galaxy S23 (SM-S911N)" 처럼 보인다. 모르면 null (코드 그대로).
    crate::devnames::ensure(&ctx.st).await;
    let (mk, md) = match row.os(11).filter(|x| !x.is_empty()) {
        Some(m) => (row.os(10), Some(m)),
        None => {
            let d = &body["video"]["data"]["device"];
            (d["make"].as_str().map(String::from), d["model"].as_str().map(String::from))
        }
    };
    body["camera_name"] = json!(crate::devnames::name(mk.as_deref(), md.as_deref()));
    body["camera_model"] = json!(md);
    let albums: Vec<J> = match ctx.db().await {
        Ok(conn) => conn
            .qn(
                concat!("WITH RECURSIVE sc AS (SELECT s.id, s.album_id, s.folder_id, s.include_subfolders, s.media_types, s.date_from, s.date_to, s.camera, s.tag_id FROM album_scopes s \
                 JOIN album_members m ON m.album_id = s.album_id AND m.user_id = %(uid)s WHERE s.status = 'approved'), \
                 sub(scope_id, id) AS (SELECT id, folder_id FROM sc UNION ALL SELECT u.scope_id, f.id FROM sub u \
                 JOIN sc ON sc.id = u.scope_id AND sc.include_subfolders JOIN folders f ON f.parent_id = u.id AND f.missing_at IS NULL) \
                 SELECT al.id, al.name FROM albums al JOIN album_members m ON m.album_id = al.id AND m.user_id = %(uid)s \
                 WHERE EXISTS (SELECT 1 FROM album_assets x WHERE x.album_id = al.id AND x.asset_id = %(aid)s AND x.reason = 'manual') \
                 OR (EXISTS (SELECT 1 FROM sub JOIN sc ON sc.id = sub.scope_id WHERE sc.album_id = al.id AND sub.id = %(fid)s AND %(mt)s = ANY(sc.media_types) \
                 AND (sc.date_from IS NULL OR %(t)s >= sc.date_from) AND (sc.date_to IS NULL OR %(t)s < sc.date_to)", super::albums::extra_cond!("%(aid)s::uuid"), ") \
                 AND NOT EXISTS (SELECT 1 FROM album_assets e WHERE e.album_id = al.id AND e.asset_id = %(aid)s AND e.reason = 'excluded')) \
                 ORDER BY al.name LIMIT 20"),
                vec![
                    ("uid", session.user_id.into()),
                    ("aid", id.into()),
                    ("fid", row.oi64(0).into()),
                    ("mt", row.os(3).into()),
                    ("t", row.ots(8).into()),
                ],
            )
            .await
            .map(|rs| rs.iter().map(|r| json!({"id": r.v(0).to_json(), "name": r.v(1).to_json()})).collect())
            .unwrap_or_else(|e| {
                tracing::warn!("info albums failed ({e})");
                vec![]
            }),
        Err(_) => vec![],
    };
    body["albums"] = J::Array(albums);
    let emb: Vec<J> = match ctx.db().await {
        Ok(conn) => match conn.q1("SELECT tags FROM asset_embedded_tags WHERE asset_id = %s", crate::args![id]).await {
            Ok(Some(r)) => r.strs(0).into_iter().map(J::String).collect(),
            Ok(None) => vec![],
            Err(e) => {
                tracing::warn!("info embedded tags failed ({e})");
                vec![]
            }
        },
        Err(_) => vec![],
    };
    body["embedded_tags"] = J::Array(emb);
    Ok(json_with(&body, &[("Cache-Control", "private, no-cache")]))
}

async fn info(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    info_with(&ctx, &asset_id, NORMAL).await
}
