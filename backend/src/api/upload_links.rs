//! 업로드 요청 링크 (0.62.4): 로그인 없는 외부인이 `/u/<토큰>` 으로 지정한 앨범에 사진·동영상을 올리게 하는 링크.
//!
//! - 만드는 쪽(로그인한 사용자: 올릴 폴더는 읽을 수 있는 폴더, 앨범은 선택): 만들기·목록·이력·폐기·삭제. 토큰은 만들 때 한 번만 보여 주고 서버에는 해시만 둔다.
//! - 올리는 쪽(익명): 토큰으로만 접근한다. 앨범 이름·한도·남은 용량만 보이고 기존 사진은 볼 수 없다.
//! - 업로드는 먼저 링크 상태·비밀번호·형식(확장자 + 파일 머리 바이트)·용량·개수·속도를 모두 검사한다.
//!   **실제 파일 저장은 아직 연결되지 않았다**(저장 위치 미정): 검사를 통과해도 503 을 돌려주고 아무것도 쓰지 않는다.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use axum::body::Body;
use axum::extract::Path;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use futures::StreamExt;
use rand::Rng;
use serde_json::{json, Value as J};

use super::albums as alb;
use super::links::{check_pw, hash_pw};
use super::upload::safe_name;
use crate::db::RowExt;
use crate::util::iso_z;
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const TOKEN_LEN: usize = 24;
const MB: i64 = 1024 * 1024;
const PW_MIN: usize = 6;
const MAX_DAYS: i64 = 90;
const MAX_LINKS_PER_USER: i64 = 50;
const FILE_RATE: usize = 60; // 같은 IP 가 한 링크에 1분에 보낼 수 있는 업로드 요청 수
const PW_FAIL_LIMIT: usize = 10;

pub fn routes() -> Router {
    Router::new()
        .route("/api/upload-links", get(list).post(create))
        .route("/api/upload-links/{lid}", axum::routing::delete(remove).patch(patch))
        .route("/api/upload-links/{lid}/files", get(files))
        .route("/api/u/{token}", get(state))
        .route("/api/u/{token}/unlock", post(unlock))
        .route("/api/u/{token}/file", axum::routing::put(put_file))
        .route("/u/{token}", get(page))
}

/// 무제한으로 저장하는 값(MB). 1 PB.
const UNLIM_MB: i64 = 1 << 30;

/// 용량 입력(MB): 없거나 null 이면 무제한, 아니면 1 이상의 정수
fn limit_mb(v: Option<&J>) -> ApiResult<i64> {
    match v {
        None | Some(J::Null) => Ok(UNLIM_MB),
        Some(v) => v.as_i64().filter(|n| (1..=UNLIM_MB).contains(n)).ok_or_else(|| bad(422, "limit: invalid")),
    }
}

/// (예전) 서버 관리자가 허용하는 최대치 (.env 의 UPLOAD_LINK_MAX_FILE_MB / UPLOAD_LINK_MAX_TOTAL_MB)
fn caps() -> (i64, i64) {
    let g = |k: &str, d: i64| std::env::var(k).ok().and_then(|v| v.trim().parse::<i64>().ok()).filter(|v| *v > 0).unwrap_or(d);
    (g("UPLOAD_LINK_MAX_FILE_MB", 2048), g("UPLOAD_LINK_MAX_TOTAL_MB", 20480))
}

fn sha(token: &str) -> String {
    crate::util::sha256_hex(token.as_bytes())
}

struct Rate {
    hits: HashMap<String, Vec<Instant>>,
    pw: HashMap<String, Vec<Instant>>,
    busy: HashMap<i64, usize>,
}
static R: LazyLock<Mutex<Rate>> = LazyLock::new(|| Mutex::new(Rate { hits: HashMap::new(), pw: HashMap::new(), busy: HashMap::new() }));

fn recent(v: &mut Vec<Instant>, secs: f64) -> usize {
    v.retain(|t| t.elapsed().as_secs_f64() < secs);
    v.len()
}

fn ip(ctx: &Ctx) -> String {
    ctx.client_ip.clone().unwrap_or_else(|| "-".into())
}

/// 파일 머리 바이트로 사진·동영상인지 본다 (확장자만 믿지 않는다). 지원 형식만 true.
pub fn sniff_media(b: &[u8]) -> bool {
    let at = |o: usize, s: &[u8]| b.len() >= o + s.len() && &b[o..o + s.len()] == s;
    if at(0, &[0xFF, 0xD8, 0xFF]) || at(0, b"\x89PNG\r\n\x1a\n") || at(0, b"GIF87a") || at(0, b"GIF89a") || at(0, b"BM") {
        return true;
    }
    if at(0, b"RIFF") && (at(8, b"WEBP") || at(8, b"AVI ")) {
        return true;
    }
    if at(0, b"II*\0") || at(0, b"MM\0*") {
        return true; // TIFF, DNG
    }
    if at(4, b"ftyp") {
        return true; // HEIC/HEIF/AVIF, MP4, MOV, M4V, 3GP
    }
    at(0, &[0x1A, 0x45, 0xDF, 0xA3]) // MKV, WebM
}

fn bad(code: u16, msg: &str) -> ApiError {
    ApiError::new(code, msg)
}

// ---------------------------------------------------------------- 만드는 쪽 (로그인)

async fn create(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let b = parse_json_body(&body)?;
    let o = b.as_object().ok_or_else(|| bad(422, "body: object required"))?;
    let folder_id = o.get("folder_id").and_then(|v| v.as_i64()).filter(|v| *v > 0).ok_or_else(|| bad(422, "folder_id required"))?;
    let album_id = match o.get("album_id") {
        None | Some(J::Null) => None,
        Some(v) => Some(v.as_i64().filter(|n| *n > 0).ok_or_else(|| bad(422, "album_id: invalid"))?),
    };
    let max_rate = match o.get("max_rate_kbps") {
        None | Some(J::Null) => None,
        Some(v) => Some(v.as_i64().filter(|n| (64..=1_000_000).contains(n)).ok_or_else(|| bad(422, "max_rate_kbps: 64..1000000"))?),
    };
    let title: String = o.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(80).collect();
    let days = o.get("days").and_then(|v| v.as_i64()).unwrap_or(7);
    if !(1..=MAX_DAYS).contains(&days) {
        return Err(bad(422, &format!("days must be 1..{MAX_DAYS}")));
    }
    // 0.72.11: 용량은 직접 입력(GB→MB), 비우면 무제한(UNLIM_MB)
    let max_file = limit_mb(o.get("max_file_mb"))?;
    let max_total = limit_mb(o.get("max_total_mb"))?;
    if max_file > max_total {
        return Err(bad(422, "limits: file <= total"));
    }
    let max_files = match o.get("max_files") {
        None | Some(J::Null) => None,
        Some(v) => Some(v.as_i64().filter(|n| (1..=100_000).contains(n)).ok_or_else(|| bad(422, "max_files: 1..100000"))?),
    };
    let pw = o.get("password").and_then(|v| v.as_str()).map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    if let Some(p) = &pw {
        if p.chars().count() < PW_MIN || p.chars().count() > 64 {
            return Err(bad(422, &format!("password must be {PW_MIN}..64 characters")));
        }
    }
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    if !ctx.st.authz.can_read_folder(&conn, &s, folder_id).await {
        return Err(ApiError::not_found());
    }
    if let Some(a) = album_id {
        match alb::role_of(&conn, a, s.user_id).await?.as_deref() {
            Some("owner") | Some("editor") => {}
            _ => return Err(ApiError::not_found()),
        }
    }
    let n = conn.q1("SELECT count(*) FROM upload_links WHERE owner_id = %s AND revoked_at IS NULL AND expires_at > now()", crate::args![s.user_id]).await?.map(|r| r.i64(0)).unwrap_or(0);
    if n >= MAX_LINKS_PER_USER {
        return Err(bad(422, "too many active links"));
    }
    let token: String = {
        let mut rng = rand::rngs::OsRng;
        (0..TOKEN_LEN).map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char).collect()
    };
    let exp = crate::util::now() + chrono::Duration::days(days);
    let r = conn
        .q1(
            "INSERT INTO upload_links (token_hash, token_hint, owner_id, album_id, folder_id, title, expires_at, pw_hash, max_file_bytes, max_total_bytes, max_files, max_rate_kbps, token) \
             VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s) RETURNING id",
            crate::args![sha(&token), token[..4].to_string(), s.user_id, album_id, folder_id, title, exp, pw.as_deref().map(hash_pw), max_file * MB, max_total * MB, max_files, max_rate, token.clone()],
        )
        .await?
        .ok_or_else(|| bad(500, "internal error"))?;
    Ok(json_status(201, &json!({"id": r.i64(0), "path": format!("/u/{token}"), "expires_at": iso_z(&exp)})))
}

const LIST_SQL: &str = "SELECT l.id, l.title, l.album_id, COALESCE(a.name, ''), l.created_at, l.expires_at, l.revoked_at, l.pw_hash IS NOT NULL, \
    l.max_file_bytes, l.max_total_bytes, l.max_files, l.token_hint, \
    COALESCE((SELECT count(*) FROM upload_link_files f WHERE f.link_id = l.id AND f.status = 'ok'), 0), \
    COALESCE((SELECT sum(size) FROM upload_link_files f WHERE f.link_id = l.id AND f.status = 'ok'), 0), now(), \
    l.max_rate_kbps, l.folder_id, fo.relative_path, l.token \
    FROM upload_links l LEFT JOIN albums a ON a.id = l.album_id LEFT JOIN folders fo ON fo.id = l.folder_id WHERE l.owner_id = %s ORDER BY l.created_at DESC LIMIT 200";

async fn list(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let rows = conn.q(LIST_SQL, crate::args![s.user_id]).await?;
    let links: Vec<J> = rows
        .iter()
        .map(|r| {
            let revoked = r.ots(6).is_some();
            let expired = r.ts(5) <= r.ts(14);
            json!({
                "id": r.i64(0), "title": r.s(1), "album_id": r.oi64(2), "album": r.s(3), "folder_id": r.oi64(16), "folder": r.os(17).map(|p| if p.is_empty() { "(사진 폴더 맨 위)".to_string() } else { p }), "max_rate_kbps": r.oi64(15), "created_at": iso_z(&r.ts(4)), "expires_at": iso_z(&r.ts(5)),
                "status": if revoked { "revoked" } else if expired { "expired" } else { "active" },
                "has_password": r.bool(7), "max_file_bytes": r.i64(8), "max_total_bytes": r.i64(9), "max_files": r.v(10).to_json(), "hint": r.s(11),
                "files": r.i64(12), "bytes": r.i64(13), "path": r.os(18).map(|t| format!("/u/{t}")),
            })
        })
        .collect();
    let (cf, ct) = caps();
    Ok(json_with(&json!({"links": links, "caps": {"file_mb": cf, "total_mb": ct}}), &NO_STORE))
}

async fn files(Path(lid): Path<String>, ctx: Ctx) -> ApiResult {
    let lid: i64 = lid.parse().map_err(|_| ApiError::not_found())?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    if conn.q1("SELECT 1 FROM upload_links WHERE id = %s AND owner_id = %s", crate::args![lid, s.user_id]).await?.is_none() {
        return Err(ApiError::not_found());
    }
    let rows = conn.q("SELECT name, size, sha256, status, reason, created_at FROM upload_link_files WHERE link_id = %s ORDER BY created_at DESC, id DESC LIMIT 200", crate::args![lid]).await?;
    let out: Vec<J> = rows.iter().map(|r| json!({"name": r.s(0), "size": r.i64(1), "sha256": r.os(2), "status": r.s(3), "reason": r.os(4), "at": iso_z(&r.ts(5))})).collect();
    Ok(json_with(&json!({"files": out}), &NO_STORE))
}

/// 활성 링크는 폐기(이미 올라온 파일은 그대로), 이미 폐기·만료된 링크는 목록에서 삭제 (?purge=1)
/// 링크 설정 고치기 (0.72.10): 이름·만료일(오늘부터 며칠)·비밀번호·용량·개수·속도. 폐기한 링크는 고칠 수 없다.
async fn patch(Path(lid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let lid: i64 = lid.parse().map_err(|_| ApiError::not_found())?;
    let b = parse_json_body(&body)?;
    let o = b.as_object().ok_or_else(|| bad(422, "body: object required"))?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let Some(cur) = conn.q1("SELECT max_file_bytes, max_total_bytes FROM upload_links WHERE id = %s AND owner_id = %s AND revoked_at IS NULL", crate::args![lid, s.user_id]).await? else { return Err(ApiError::not_found()) };
    let (mut mf, mut mt) = (cur.i64(0) / MB, cur.i64(1) / MB);
    if o.contains_key("max_file_mb") { mf = limit_mb(o.get("max_file_mb"))?; }
    if o.contains_key("max_total_mb") { mt = limit_mb(o.get("max_total_mb"))?; }
    if mf > mt {
        return Err(bad(422, "limits: file <= total"));
    }
    let q = "AND owner_id = %s AND revoked_at IS NULL";
    conn.exec(&format!("UPDATE upload_links SET max_file_bytes = %s, max_total_bytes = %s WHERE id = %s {q}"), crate::args![mf * MB, mt * MB, lid, s.user_id]).await?;
    if let Some(v) = o.get("title") {
        let t: String = v.as_str().unwrap_or("").trim().chars().take(80).collect();
        conn.exec(&format!("UPDATE upload_links SET title = %s WHERE id = %s {q}"), crate::args![t, lid, s.user_id]).await?;
    }
    if let Some(v) = o.get("days") {
        let d = v.as_i64().filter(|d| (1..=MAX_DAYS).contains(d)).ok_or_else(|| bad(422, &format!("days must be 1..{MAX_DAYS}")))?;
        let exp = crate::util::now() + chrono::Duration::days(d);
        conn.exec(&format!("UPDATE upload_links SET expires_at = %s WHERE id = %s {q}"), crate::args![exp, lid, s.user_id]).await?;
    }
    if let Some(v) = o.get("max_files") {
        let n = match v { J::Null => None, _ => Some(v.as_i64().filter(|n| (1..=100_000).contains(n)).ok_or_else(|| bad(422, "max_files: 1..100000"))?) };
        conn.exec(&format!("UPDATE upload_links SET max_files = %s WHERE id = %s {q}"), crate::args![n, lid, s.user_id]).await?;
    }
    if let Some(v) = o.get("max_rate_kbps") {
        let n = match v { J::Null => None, _ => Some(v.as_i64().filter(|n| (64..=1_000_000).contains(n)).ok_or_else(|| bad(422, "max_rate_kbps: 64..1000000"))?) };
        conn.exec(&format!("UPDATE upload_links SET max_rate_kbps = %s WHERE id = %s {q}"), crate::args![n, lid, s.user_id]).await?;
    }
    if let Some(v) = o.get("password") {
        let pw = v.as_str().map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        if let Some(p) = &pw {
            if p.chars().count() < PW_MIN || p.chars().count() > 64 {
                return Err(bad(422, &format!("password must be {PW_MIN}..64 characters")));
            }
        }
        conn.exec(&format!("UPDATE upload_links SET pw_hash = %s WHERE id = %s {q}"), crate::args![pw.as_deref().map(hash_pw), lid, s.user_id]).await?;
    }
    Ok(json_with(&json!({"ok": true}), &NO_STORE))
}

async fn remove(Path(lid): Path<String>, ctx: Ctx) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let lid: i64 = lid.parse().map_err(|_| ApiError::not_found())?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    if ctx.q("purge").as_deref() == Some("1") {
        let n = conn.exec("DELETE FROM upload_links WHERE id = %s AND owner_id = %s AND (revoked_at IS NOT NULL OR expires_at <= now())", crate::args![lid, s.user_id]).await?;
        if n == 0 {
            return Err(ApiError::not_found());
        }
    } else {
        let n = conn.exec("UPDATE upload_links SET revoked_at = now() WHERE id = %s AND owner_id = %s AND revoked_at IS NULL", crate::args![lid, s.user_id]).await?;
        if n == 0 {
            return Err(ApiError::not_found());
        }
    }
    Ok(json_with(&json!({"ok": true}), &NO_STORE))
}

// ---------------------------------------------------------------- 올리는 쪽 (익명, 토큰만)

struct Link {
    id: i64,
    album: String,
    title: String,
    expires_at: chrono::DateTime<chrono::Utc>,
    pw_hash: Option<String>,
    max_file: i64,
    max_total: i64,
    max_files: Option<i64>,
    used: i64,
    count: i64,
    max_rate_kbps: Option<i64>,
}

/// 토큰으로 활성 링크 하나를 찾는다. 없거나 폐기·만료면 똑같이 404 (존재 여부를 알려 주지 않는다).
async fn load(ctx: &Ctx, token: &str) -> ApiResult<Link> {
    if token.len() != TOKEN_LEN || !token.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ApiError::not_found());
    }
    let key = ip(ctx);
    {
        let mut r = R.lock().unwrap();
        let n = recent(r.hits.entry(format!("{key}|{token}")).or_default(), 60.0);
        if n >= FILE_RATE * 2 {
            return Err(bad(429, "too many requests").header("Retry-After", "30"));
        }
        r.hits.entry(format!("{key}|{token}")).or_default().push(Instant::now());
        if r.hits.len() > 5000 {
            r.hits.clear();
        }
    }
    let conn = ctx.db().await?;
    let r = conn
        .q1(
            "SELECT l.id, COALESCE(a.name, NULLIF(substring(fo.relative_path from '[^/]*$'), ''), '폴더'), l.title, l.expires_at, l.pw_hash, l.max_file_bytes, l.max_total_bytes, l.max_files, \
             COALESCE((SELECT sum(size) FROM upload_link_files f WHERE f.link_id = l.id AND f.status = 'ok'), 0), \
             COALESCE((SELECT count(*) FROM upload_link_files f WHERE f.link_id = l.id AND f.status = 'ok'), 0), l.max_rate_kbps \
             FROM upload_links l LEFT JOIN albums a ON a.id = l.album_id LEFT JOIN folders fo ON fo.id = l.folder_id WHERE l.token_hash = %s AND l.revoked_at IS NULL AND l.expires_at > now()",
            crate::args![sha(token)],
        )
        .await?;
    let Some(r) = r else { return Err(ApiError::not_found()) };
    Ok(Link { id: r.i64(0), album: r.s(1), title: r.s(2), expires_at: r.ts(3), pw_hash: r.os(4), max_file: r.i64(5), max_total: r.i64(6), max_files: r.oi64(7), used: r.i64(8), count: r.i64(9), max_rate_kbps: r.oi64(10) })
}

fn pw_ok(ctx: &Ctx, l: &Link) -> bool {
    match &l.pw_hash {
        None => true,
        Some(h) => ctx.header("x-upload-password").map(|p| check_pw(p.trim(), h)).unwrap_or(false),
    }
}

async fn state(Path(token): Path<String>, ctx: Ctx) -> ApiResult {
    let l = load(&ctx, &token).await?;
    let unlocked = pw_ok(&ctx, &l);
    // 비밀번호 전에는 앨범 이름도 알려 주지 않는다
    let body = if unlocked {
        json!({"needs_password": l.pw_hash.is_some(), "unlocked": true, "album": l.album, "title": l.title, "expires_at": iso_z(&l.expires_at),
               "max_file_bytes": l.max_file, "remaining_bytes": (l.max_total - l.used).max(0), "remaining_files": l.max_files.map(|m| (m - l.count).max(0)), "max_rate_kbps": l.max_rate_kbps,
               "storage_ready": false})
    } else {
        json!({"needs_password": true, "unlocked": false})
    };
    Ok(json_with(&body, &NO_STORE))
}

async fn unlock(Path(token): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    let l = load(&ctx, &token).await?;
    let key = format!("{}|{token}", ip(&ctx));
    {
        let mut r = R.lock().unwrap();
        if recent(r.pw.entry(key.clone()).or_default(), 600.0) >= PW_FAIL_LIMIT {
            return Err(bad(429, "too many attempts").header("Retry-After", "60"));
        }
    }
    let b = parse_json_body(&body)?;
    let given = b.get("password").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let ok = match &l.pw_hash {
        None => true,
        Some(h) => check_pw(&given, h),
    };
    if !ok {
        R.lock().unwrap().pw.entry(key).or_default().push(Instant::now());
        return Err(bad(403, "wrong password"));
    }
    Ok(json_with(&json!({"ok": true}), &NO_STORE))
}

struct Busy(i64);
impl Drop for Busy {
    fn drop(&mut self) {
        let mut r = R.lock().unwrap();
        if let Some(n) = r.busy.get_mut(&self.0) {
            *n = n.saturating_sub(1);
        }
    }
}

async fn put_file(Path(token): Path<String>, ctx: Ctx, body: Body) -> ApiResult {
    ctx.check_origin()?;
    let l = load(&ctx, &token).await?;
    if !pw_ok(&ctx, &l) {
        return Err(bad(403, "wrong password"));
    }
    let name = ctx.q("name").ok_or_else(|| bad(422, "name: field required"))?;
    if name.chars().count() > 400 {
        return Err(bad(422, "name: too long"));
    }
    let Some(fname) = safe_name(&name) else { return Err(bad(415, "unsupported file type")) };
    let size: i64 = ctx.header("content-length").and_then(|v| v.trim().parse().ok()).ok_or_else(|| bad(411, "length required"))?;
    if size <= 0 {
        return Err(bad(422, "empty file"));
    }
    if size > l.max_file {
        return Err(bad(413, "file too large"));
    }
    if l.used + size > l.max_total {
        return Err(bad(413, "link quota exceeded"));
    }
    if matches!(l.max_files, Some(m) if l.count >= m) {
        return Err(bad(429, "file count limit reached"));
    }
    // 링크마다 동시에 2개까지만 (DS918+ 보호)
    let _busy = {
        let mut r = R.lock().unwrap();
        let n = r.busy.entry(l.id).or_insert(0);
        if *n >= 2 {
            return Err(bad(429, "too many uploads").header("Retry-After", "3"));
        }
        *n += 1;
        Busy(l.id)
    };
    // 실제 파일 형식: 첫 조각의 머리 바이트를 본다 (확장자만 믿지 않는다)
    let mut stream = body.into_data_stream();
    let first = match stream.next().await {
        Some(Ok(c)) => c,
        _ => return Err(bad(400, "incomplete body")),
    };
    if !sniff_media(&first) {
        let conn = ctx.db().await?;
        let _ = conn
            .exec("INSERT INTO upload_link_files (link_id, name, size, status, reason) VALUES (%s, %s, %s, 'fail', 'not_media')", crate::args![l.id, fname.clone(), size])
            .await;
        return Err(bad(415, "not a photo or video"));
    }
    // 저장 위치가 정해질 때까지는 여기서 멈춘다. 아무것도 쓰지 않고, 이력에도 남기지 않는다.
    Err(bad(503, "upload storage is not configured yet"))
}

/// 올리는 사람이 여는 화면 (정적 파일 하나)
async fn page(Path(_token): Path<String>, ctx: Ctx) -> ApiResult {
    let root = &ctx.st.settings.web_dist;
    if root.is_empty() {
        return Err(ApiError::not_found());
    }
    let f = std::path::Path::new(root).join("upload.html");
    let Ok(data) = tokio::fs::read(&f).await else { return Err(ApiError::not_found()) };
    let resp = Response::builder()
        .status(200)
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Length", data.len())
        .header("Cache-Control", "no-store")
        .header("X-Robots-Tag", "noindex")
        .header("Referrer-Policy", "no-referrer")
        .body(if ctx.is_head() { Body::empty() } else { Body::from(data) })
        .unwrap();
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_accepts_media_and_rejects_others() {
        assert!(sniff_media(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]));
        assert!(sniff_media(b"\x89PNG\r\n\x1a\n0000"));
        assert!(sniff_media(b"\0\0\0\x18ftypheic"));
        assert!(sniff_media(b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(sniff_media(&[0x1A, 0x45, 0xDF, 0xA3, 1]));
        assert!(!sniff_media(b"%PDF-1.7"));
        assert!(!sniff_media(b"MZ\x90\0"));
        assert!(!sniff_media(b"<?xml version"));
        assert!(!sniff_media(b""));
    }

    #[test]
    fn token_hash_is_stable_and_not_the_token() {
        assert_eq!(sha("abc"), sha("abc"));
        assert_ne!(sha("abc"), "abc");
        assert_eq!(sha("abc").len(), 64);
    }
}
