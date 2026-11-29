//! 링크 공유 (예전 api/links.py): 로그인 없이 `/s/<토큰>` 주소만으로 사진 몇 장이나 앨범 하나를 읽기 전용으로 보여 준다.
//!
//! - 링크는 만든 사람이 직접 고른 것만 가리킨다 (사진: 만든 사람의 폴더 권한 확인 / 앨범: 주인만).
//! - 폐기와 만료는 다음 요청부터 바로 막는다. 상세 정보(EXIF·위치·폴더·파일 이름)는 내보내지 않는다.
//! - 토큰은 암호학적 난수 8자(62^8). 틀린 토큰이 몰리면 잠시 막는다.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::Path;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use rand::Rng;
use serde::Deserialize;
use serde_json::{json, Map, Value as J};
use uuid::Uuid;

use super::albums as alb;
use super::media;
use super::timeline::{decode_cursor, encode_cursor};
use super::AppState;
use crate::db::{self, Arg, RowExt};
use crate::req::{lenient_bool, lenient_int, lenient_int_p, opt_str_max, opt_str_max_p, parse_body, str_list_max, str_max};
use crate::sessions::AppSession;
use crate::stream;
use crate::util::{iso_z, iso_z_opt};
use crate::web::*;

mod recipient;
use recipient::*;

mod zip_download;
use zip_download::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const TOKEN_LEN: usize = 8;
const MAX_ASSETS: usize = 200;
const PAGE: i64 = 300;
const MAX_DAYS: i64 = 3650;
const FAIL_LIMIT: usize = 60;
const FAIL_WINDOW: f64 = 600.0;
const LINK_TTL: f64 = 3.0;
const GATE_TTL: f64 = 10.0;
const PW_MIN: usize = 6;
const PW_MAX: usize = 64;
const PW_FAIL_LIMIT: usize = 10;
const PW_FAIL_WINDOW: f64 = 600.0;
const UNLOCK_SECONDS: i64 = 12 * 3600;
const ZIP_MAX: usize = 250;

const COLS: &str = "id, token, kind, album_id, COALESCE(cardinality(asset_ids), 0), title, allow_download, expires_at, views, created_at, pw_hash IS NOT NULL";

/// share_links 한 줄 (받는 쪽에서 쓰는 값)
#[derive(Clone)]
struct Link {
    id: i64,
    owner_id: i64,
    kind: String,
    album_id: Option<i64>,
    asset_ids: Vec<Uuid>,
    title: String,
    allow_download: bool,
    pw_hash: Option<String>,
}

struct Caches {
    links: HashMap<String, (Instant, Link)>,
    gates: HashMap<(i64, Uuid), (Instant, String)>,
    fails: HashMap<String, Vec<Instant>>,
    pwfails: HashMap<String, Vec<Instant>>,
}

static C: LazyLock<Mutex<Caches>> =
    LazyLock::new(|| Mutex::new(Caches { links: HashMap::new(), gates: HashMap::new(), fails: HashMap::new(), pwfails: HashMap::new() }));

pub fn routes() -> Router {
    Router::new()
        .route("/api/links", get(list_links).post(create_link))
        .route("/api/links/{lid}", get(link_detail).patch(link_patch).delete(revoke_link))
        .route("/api/links/{lid}/restore", post(restore_link))
        .route("/api/s/{token}", get(link_items))
        .route("/api/s/{token}/state", get(link_state))
        .route("/api/s/{token}/unlock", post(link_unlock))
        .route("/api/s/{token}/info/{asset_id}", get(link_info))
        .route("/api/s/{token}/thumb/{asset_id}", get(link_thumb))
        .route("/api/s/{token}/mid/{asset_id}", get(link_mid))
        .route("/api/s/{token}/video/{asset_id}", get(link_video).head(link_video))
        .route("/api/s/{token}/motion/{asset_id}", get(link_motion).head(link_motion))
        .route("/api/s/{token}/original/{asset_id}", get(link_original).head(link_original))
        .route("/api/s/{token}/convert/{asset_id}", get(link_convert).head(link_convert))
        .route("/api/s/{token}/zip", get(link_zip))
        .route("/s/{token}", get(share_page))
}

fn client(ctx: &Ctx) -> String {
    ctx.client_ip.clone().unwrap_or_else(|| "-".into())
}

fn blocked(ctx: &Ctx) -> bool {
    let mut c = C.lock().unwrap();
    let k = client(ctx);
    let hits: Vec<Instant> = c.fails.get(&k).map(|v| v.iter().filter(|t| t.elapsed().as_secs_f64() < FAIL_WINDOW).copied().collect()).unwrap_or_default();
    let n = hits.len();
    c.fails.insert(k, hits);
    if c.fails.len() > 5000 {
        c.fails.clear();
    }
    n >= FAIL_LIMIT
}

fn miss(ctx: &Ctx) -> ApiError {
    C.lock().unwrap().fails.entry(client(ctx)).or_default().push(Instant::now());
    ApiError::not_found()
}

fn clear_caches() {
    let mut c = C.lock().unwrap();
    c.links.clear();
    c.gates.clear();
}

// ---------------------------------------------------------------- 비밀번호

fn scrypt_hex(pw: &str, salt: &[u8]) -> Option<String> {
    let params = scrypt::Params::new(14, 8, 1, 32).ok()?;
    let mut out = [0u8; 32];
    scrypt::scrypt(pw.as_bytes(), salt, &params, &mut out).ok()?;
    Some(hex::encode(out))
}

pub(crate) fn hash_pw(pw: &str) -> String {
    let salt = crate::util::rand_bytes(16);
    format!("s1${}${}", hex::encode(&salt), scrypt_hex(pw, &salt).unwrap_or_default())
}

pub(crate) fn check_pw(pw: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 3 {
        return false;
    }
    let Ok(salt) = hex::decode(parts[1]) else { return false };
    match scrypt_hex(pw, &salt) {
        Some(h) => crate::util::ct_eq(&h, parts[2]),
        None => false,
    }
}

fn unlock_cookie(token: &str) -> String {
    format!("shl_{token}")
}

fn unlock_sig(secret: &str, token: &str, stored: &str, exp: i64) -> String {
    crate::util::hmac_hex(secret.as_bytes(), format!("link:{token}:{stored}:{exp}").as_bytes())
}

/// 쿠키 값("만료.서명")이 이 링크·비밀번호 해시에 대해 아직 유효한지 (순수 함수)
fn unlock_valid(secret: &str, token: &str, stored: &str, cookie: &str, now: f64) -> bool {
    let parts: Vec<&str> = cookie.split('.').collect();
    if parts.len() != 2 {
        return false;
    }
    let Ok(exp) = parts[0].trim().parse::<i64>() else { return false };
    exp as f64 > now && crate::util::ct_eq(parts[1], &unlock_sig(secret, token, stored, exp))
}

fn unlocked(ctx: &Ctx, token: &str, stored: &str) -> bool {
    let v = ctx.cookies().get(&unlock_cookie(token)).cloned().unwrap_or_default();
    unlock_valid(&ctx.st.settings.session_secret, token, stored, &v, crate::util::now_f64())
}

// ---------------------------------------------------------------- 만들기·보기·폐기 (로그인한 사용자)

fn write_check(ctx: &Ctx) -> ApiResult<()> {
    ctx.check_origin()?;
    ctx.check_csrf()
}

fn row_json(r: &tokio_postgres::Row) -> Map<String, J> {
    let v = json!({
        "id": r.i64(0), "token": r.s(1), "kind": r.s(2), "album_id": r.v(3).to_json(), "count": r.i64(4), "title": r.v(5).to_json(),
        "allow_download": r.bool(6), "expires_at": iso_z_opt(r.ots(7)), "views": r.v(8).to_json(), "created_at": iso_z(&r.ts(9)),
        "has_password": r.bool(10),
    });
    match v {
        J::Object(m) => m,
        _ => Map::new(),
    }
}

/// 읽을 수 있는 사진 id 만 (태그와 같은 규칙)
async fn readable(ctx: &Ctx, s: &AppSession, ids: &[Uuid]) -> ApiResult<Vec<Uuid>> {
    let conn = ctx.db().await?;
    let rows = conn
        .q(
            "SELECT id, folder_id FROM assets WHERE id = ANY(%s::uuid[]) AND status IN ('active', 'processing') AND NOT motion_hidden",
            crate::args![ids.to_vec()],
        )
        .await?;
    let mut ok: HashMap<i64, bool> = HashMap::new();
    let mut out = Vec::new();
    for r in rows {
        let fid = r.i64(1);
        if !ok.contains_key(&fid) {
            let v = ctx.st.authz.can_read_folder(&conn, s, fid).await;
            ok.insert(fid, v);
        }
        if ok[&fid] {
            out.push(r.uuid(0));
        }
    }
    Ok(out)
}

/// POST /api/links 본문 (예전처럼 모르는 필드는 무시한다)
#[derive(Deserialize)]
struct CreateLinkReq {
    #[serde(deserialize_with = "str_max::<_, { usize::MAX }>")]
    kind: String,
    #[serde(default, deserialize_with = "str_list_max::<_, MAX_ASSETS>")]
    asset_ids: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient_int")]
    album_id: Option<i64>,
    #[serde(default, deserialize_with = "lenient_int")]
    days: Option<i64>,
    #[serde(default, deserialize_with = "lenient_bool")]
    allow_download: Option<bool>,
    #[serde(default, deserialize_with = "str_max::<_, 80>")]
    title: String,
    #[serde(default, deserialize_with = "opt_str_max::<_, PW_MAX>")]
    password: Option<String>,
}

/// PATCH /api/links/{id} 본문. days·password 는 null 로 보냈는지(=지우기)와 안 보냈는지가 다르다.
#[derive(Deserialize)]
struct PatchLinkReq {
    #[serde(default, deserialize_with = "lenient_int_p")]
    days: Option<Option<i64>>,
    #[serde(default, deserialize_with = "opt_str_max_p::<_, PW_MAX>")]
    password: Option<Option<String>>,
    #[serde(default, deserialize_with = "lenient_bool")]
    allow_download: Option<bool>,
    #[serde(default, deserialize_with = "str_list_max::<_, MAX_ASSETS>")]
    asset_ids: Option<Vec<String>>,
    #[serde(default, deserialize_with = "str_list_max::<_, MAX_ASSETS>")]
    add_asset_ids: Option<Vec<String>>,
}

/// POST /api/l/{token}/unlock 본문
#[derive(Deserialize)]
struct UnlockReq {
    #[serde(deserialize_with = "str_max::<_, PW_MAX>")]
    password: String,
}

async fn create_link(ctx: Ctx, body: Bytes) -> ApiResult {
    let CreateLinkReq { kind, asset_ids, album_id, days, allow_download, title, password } = parse_body(&body)?;
    if kind != "assets" && kind != "album" {
        return Err(ApiError::unprocessable("kind: string does not match pattern"));
    }
    let asset_ids = asset_ids.unwrap_or_default();
    if matches!(album_id, Some(a) if a < 1) {
        return Err(ApiError::unprocessable("album_id: out of range"));
    }
    let allow_download = allow_download.unwrap_or(true);
    write_check(&ctx)?;
    if let Some(d) = days {
        if !(1..=MAX_DAYS).contains(&d) {
            return Err(ApiError::new(422, format!("days must be 1..{MAX_DAYS} or null")));
        }
    }
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let mut ids: Option<Vec<Uuid>> = None;
    if kind == "assets" {
        let mut wanted: Vec<Uuid> = Vec::new();
        for i in &asset_ids {
            if let Some(u) = parse_uuid_lenient(i) {
                if !wanted.contains(&u) {
                    wanted.push(u);
                }
            }
        }
        if wanted.is_empty() {
            return Err(ApiError::new(422, "no photos"));
        }
        let ok = readable(&ctx, &s, &wanted).await?;
        if ok.is_empty() {
            return Err(ApiError::not_found());
        }
        ids = Some(ok);
    } else {
        let Some(aid) = album_id else { return Err(ApiError::new(422, "album_id required")) };
        let conn = ctx.db().await?;
        if alb::role_of(&conn, aid, s.user_id).await?.as_deref() != Some("owner") {
            return Err(ApiError::not_found());
        }
    }
    let pw = password.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    if let Some(p) = &pw {
        if p.chars().count() < PW_MIN {
            return Err(ApiError::new(422, format!("password must be at least {PW_MIN} characters")));
        }
    }
    let pw_hash = pw.as_deref().map(hash_pw);
    let exp = days.map(|d| crate::util::now() + chrono::Duration::days(d));
    for _ in 0..5 {
        let token: String = {
            let mut rng = rand::rngs::OsRng;
            (0..TOKEN_LEN).map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char).collect()
        };
        let conn = ctx.db().await?;
        let r = conn
            .q1(
                &format!(
                    "INSERT INTO share_links (token, owner_id, kind, album_id, asset_ids, title, allow_download, expires_at, pw_hash) \
                     VALUES (%s, %s, %s, %s, %s::uuid[], %s, %s, %s, %s) ON CONFLICT (token) DO NOTHING RETURNING {COLS}"
                ),
                crate::args![
                    token.clone(),
                    s.user_id,
                    kind.clone(),
                    if kind == "album" { album_id } else { None },
                    ids.clone(),
                    title.trim().to_string(),
                    allow_download,
                    exp,
                    pw_hash.clone()
                ],
            )
            .await?;
        if let Some(r) = r {
            let mut out = row_json(&r);
            out.insert("path".into(), J::String(format!("/s/{token}")));
            let mut resp = json_status(201, &J::Object(out));
            set_header(&mut resp, "Cache-Control", "private, no-store");
            return Ok(resp);
        }
    }
    Err(ApiError::new(500, "could not allocate a token"))
}

async fn list_links(ctx: Ctx) -> ApiResult {
    let album_id = ctx.q_int_opt("album_id")?;
    if matches!(album_id, Some(a) if a < 1) {
        return Err(ApiError::unprocessable("album_id: out of range"));
    }
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut q = format!("SELECT {COLS} FROM share_links WHERE owner_id = %s AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())");
    let mut args: Vec<Arg> = vec![s.user_id.into()];
    if let Some(a) = album_id {
        q.push_str(" AND album_id = %s");
        args.push(a.into());
    }
    let rows = conn.q(&(q + " ORDER BY created_at DESC LIMIT 100"), args).await?;
    let aids: Vec<i64> = rows.iter().filter_map(|r| r.oi64(3)).filter(|a| *a != 0).collect();
    let mut names: HashMap<i64, String> = HashMap::new();
    if !aids.is_empty() {
        for r in conn.q("SELECT id, name FROM albums WHERE id = ANY(%s)", crate::args![aids]).await? {
            names.insert(r.i64(0), r.s(1));
        }
    }
    let links: Vec<J> = rows
        .iter()
        .map(|r| {
            let mut m = row_json(r);
            m.insert("path".into(), J::String(format!("/s/{}", r.s(1))));
            m.insert("album_name".into(), r.oi64(3).and_then(|a| names.get(&a).cloned()).map(J::String).unwrap_or(J::Null));
            J::Object(m)
        })
        .collect();
    Ok(json_with(&json!({"links": links}), &NO_STORE))
}

fn lid_of(s: &str) -> ApiResult<i64> {
    s.trim().parse::<i64>().map_err(|_| ApiError::unprocessable("lid: invalid integer"))
}

async fn owned(conn: &db::Db, lid: i64, uid: i64) -> ApiResult<Option<tokio_postgres::Row>> {
    Ok(conn
        .q1(
            &format!("SELECT {COLS}, asset_ids FROM share_links WHERE id = %s AND owner_id = %s AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())"),
            crate::args![lid, uid],
        )
        .await?)
}

fn uuids_of(r: &tokio_postgres::Row, i: usize) -> Vec<Uuid> {
    match r.v(i) {
        crate::db::Val::Arr(a) => a.iter().filter_map(|x| x.as_uuid()).collect(),
        _ => vec![],
    }
}

/// 내 링크 하나: 설정과 (사진 링크면) 담긴 사진 목록
async fn link_detail(Path(lid): Path<String>, ctx: Ctx) -> ApiResult {
    let lid = lid_of(&lid)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let Some(r) = owned(&conn, lid, s.user_id).await? else { return Err(ApiError::not_found()) };
    let mut out = row_json(&r);
    out.insert("path".into(), J::String(format!("/s/{}", r.s(1))));
    out.insert("items".into(), json!([]));
    let ids = uuids_of(&r, 11);
    if r.s(2) == "album" {
        let n = conn.q1("SELECT name FROM albums WHERE id = %s", crate::args![r.oi64(3)]).await?;
        out.insert("album_name".into(), n.map(|n| J::String(n.s(0))).unwrap_or(J::Null));
    } else if !ids.is_empty() {
        let rows = conn
            .q(
                "SELECT id, media_type FROM assets WHERE id = ANY(%s::uuid[]) AND status IN ('active', 'processing') AND NOT motion_hidden \
                 ORDER BY effective_time DESC NULLS LAST, id DESC",
                crate::args![ids],
            )
            .await?;
        out.insert("items".into(), J::Array(rows.iter().map(|x| json!({"id": x.uuid(0).to_string(), "type": x.s(1)})).collect()));
    }
    Ok(json_with(&J::Object(out), &NO_STORE))
}

async fn link_patch(Path(lid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let lid = lid_of(&lid)?;
    let PatchLinkReq { days: days_p, password: password_p, allow_download, asset_ids: keep, add_asset_ids: add } = parse_body(&body)?;
    let (days_set, days) = (days_p.is_some(), days_p.flatten());
    let (password_set, password) = (password_p.is_some(), password_p.flatten());
    write_check(&ctx)?;
    let mut sets: Vec<&str> = Vec::new();
    let mut args: Vec<Arg> = Vec::new();
    if days_set {
        if let Some(d) = days {
            if !(1..=MAX_DAYS).contains(&d) {
                return Err(ApiError::new(422, format!("days must be 1..{MAX_DAYS} or null")));
            }
        }
        sets.push("expires_at = %s");
        args.push(days.filter(|d| *d != 0).map(|d| crate::util::now() + chrono::Duration::days(d)).into());
    }
    if password_set {
        let pw = password.unwrap_or_default().trim().to_string();
        if !pw.is_empty() && pw.chars().count() < PW_MIN {
            return Err(ApiError::new(422, format!("password must be at least {PW_MIN} characters")));
        }
        sets.push("pw_hash = %s");
        args.push(if pw.is_empty() { Arg::Null } else { hash_pw(&pw).into() });
    }
    if let Some(a) = allow_download {
        sets.push("allow_download = %s");
        args.push(a.into());
    }
    let (s, r) = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        let Some(r) = owned(&conn, lid, s.user_id).await? else { return Err(ApiError::not_found()) };
        (s, r)
    };
    if keep.is_some() || add.as_ref().map(|a| !a.is_empty()).unwrap_or(false) {
        if r.s(2) != "assets" {
            return Err(ApiError::new(422, "only photo links hold a photo list"));
        }
        let mut cur: Vec<Uuid> = uuids_of(&r, 11);
        if let Some(keep) = &keep {
            let have: HashSet<Uuid> = cur.iter().copied().collect();
            cur = Vec::new();
            for i in keep {
                let Some(u) = parse_uuid_lenient(i) else { return Err(ApiError::new(422, "bad id")) };
                if !have.contains(&u) {
                    return Err(ApiError::new(422, "photo is not in this link"));
                }
                if !cur.contains(&u) {
                    cur.push(u);
                }
            }
        }
        let mut want: Vec<Uuid> = Vec::new();
        for i in add.as_deref().unwrap_or(&[]) {
            let Some(u) = parse_uuid_lenient(i) else { return Err(ApiError::new(422, "bad id")) };
            if !cur.contains(&u) && !want.contains(&u) {
                want.push(u);
            }
        }
        if !want.is_empty() {
            let allowed: HashSet<Uuid> = readable(&ctx, &s, &want).await?.into_iter().collect();
            cur.extend(want.into_iter().filter(|u| allowed.contains(u)));
        }
        if cur.is_empty() {
            return Err(ApiError::new(422, "at least one photo must remain"));
        }
        if cur.len() > MAX_ASSETS {
            return Err(ApiError::new(422, format!("a link holds at most {MAX_ASSETS} photos")));
        }
        sets.push("asset_ids = %s::uuid[]");
        args.push(cur.into());
    }
    let conn = ctx.db().await?;
    if !sets.is_empty() {
        args.push(lid.into());
        args.push(s.user_id.into());
        conn.exec(&format!("UPDATE share_links SET {} WHERE id = %s AND owner_id = %s", sets.join(", ")), args).await?;
    }
    let r = owned(&conn, lid, s.user_id).await?;
    clear_caches();
    let Some(r) = r else { return Err(ApiError::new(500, "internal error")) };
    let mut out = row_json(&r);
    out.insert("path".into(), J::String(format!("/s/{}", r.s(1))));
    Ok(json_with(&J::Object(out), &NO_STORE))
}

async fn revoke_link(Path(lid): Path<String>, ctx: Ctx) -> ApiResult {
    let lid = lid_of(&lid)?;
    write_check(&ctx)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    conn.exec("UPDATE share_links SET revoked_at = now() WHERE id = %s AND owner_id = %s AND revoked_at IS NULL", crate::args![lid, s.user_id]).await?;
    clear_caches();
    let mut r = no_content();
    set_header(&mut r, "Cache-Control", "private, no-store");
    Ok(r)
}

/// 폐기한 직후(30분 안) 되돌리기: 스낵바의 "되돌리기"가 부른다. 만료된 링크는 그대로 만료 상태다.
async fn restore_link(Path(lid): Path<String>, ctx: Ctx) -> ApiResult {
    let lid = lid_of(&lid)?;
    write_check(&ctx)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let n = conn
        .exec(
            "UPDATE share_links SET revoked_at = NULL WHERE id = %s AND owner_id = %s AND revoked_at IS NOT NULL AND revoked_at > now() - interval '30 minutes'",
            crate::args![lid, s.user_id],
        )
        .await?;
    clear_caches();
    if n == 0 {
        return Err(ApiError::not_found());
    }
    let mut r = no_content();
    set_header(&mut r, "Cache-Control", "private, no-store");
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip_and_rejects() {
        let h = hash_pw("correct horse");
        assert!(h.starts_with("s1$"));
        assert!(check_pw("correct horse", &h));
        assert!(!check_pw("correct horsE", &h));
        assert!(!check_pw("", &h));
        // 같은 비밀번호도 솔트가 달라 해시가 다르다
        assert_ne!(h, hash_pw("correct horse"));
    }

    #[test]
    fn password_malformed_stored_values_are_rejected() {
        for bad in ["", "s1", "s1$aa", "s1$aa$bb$cc", "s1$zz$00", "$$", "s1$$"] {
            assert!(!check_pw("x", bad), "{bad:?}");
        }
    }

    #[test]
    fn unlock_cookie_valid_expired_and_tampered() {
        let (sec, tok, stored) = ("secret-secret-secret-secret-secret-xx", "tok123", "s1$aa$bb");
        let exp = 2000_i64;
        let ok = format!("{exp}.{}", unlock_sig(sec, tok, stored, exp));
        assert!(unlock_valid(sec, tok, stored, &ok, 1000.0));
        // 만료
        assert!(!unlock_valid(sec, tok, stored, &ok, 2000.0));
        assert!(!unlock_valid(sec, tok, stored, &ok, 3000.0));
        // 만료 시각만 늘리면 서명이 맞지 않는다
        let forged = format!("{}.{}", exp + 100000, unlock_sig(sec, tok, stored, exp));
        assert!(!unlock_valid(sec, tok, stored, &forged, 1000.0));
        // 다른 링크·다른 비밀번호 해시(=비밀번호 변경)·다른 비밀키
        assert!(!unlock_valid(sec, "other", stored, &ok, 1000.0));
        assert!(!unlock_valid(sec, tok, "s1$cc$dd", &ok, 1000.0));
        assert!(!unlock_valid("another-secret-another-secret-another", tok, stored, &ok, 1000.0));
        // 형식 오류
        for bad in ["", "abc", "2000", "2000.", ".sig", "x.y", "1.2.3"] {
            assert!(!unlock_valid(sec, tok, stored, bad, 1000.0), "{bad:?}");
        }
    }
}

#[cfg(test)]
mod body_tests {
    use super::*;
    use crate::web::{b_bool, b_int, b_str, body_obj, parse_json_body};

    // 예전 검사(그대로 옮겨 둔 기준)
    fn str_list(o: &Map<String, J>, k: &str, max: usize) -> ApiResult<Option<Vec<String>>> {
        match o.get(k) {
            None | Some(J::Null) => Ok(None),
            Some(J::Array(a)) => {
                if a.len() > max {
                    return Err(ApiError::unprocessable(&format!("{k}: too many items")));
                }
                let mut out = Vec::new();
                for x in a {
                    out.push(x.as_str().ok_or_else(|| ApiError::unprocessable(&format!("{k}: must be strings")))?.to_string());
                }
                Ok(Some(out))
            }
            _ => Err(ApiError::unprocessable(&format!("{k}: must be a list"))),
        }
    }

    type OldCreate = (String, Vec<String>, Option<i64>, Option<i64>, bool, String, Option<String>);
    fn old_create(body: &[u8]) -> ApiResult<OldCreate> {
        let v = parse_json_body(body)?;
        let o = body_obj(&v)?;
        let kind = b_str(o, "kind", true, usize::MAX)?.unwrap_or_default();
        let asset_ids = str_list(o, "asset_ids", MAX_ASSETS)?.unwrap_or_default();
        let album_id = b_int(o, "album_id")?;
        let days = b_int(o, "days")?;
        let allow_download = b_bool(o, "allow_download")?.unwrap_or(true);
        let title = match o.get("title") {
            None => String::new(),
            Some(_) => b_str(o, "title", true, 80)?.unwrap_or_default(),
        };
        let password = b_str(o, "password", false, PW_MAX)?;
        Ok((kind, asset_ids, album_id, days, allow_download, title, password))
    }
    type OldPatch = (Option<i64>, bool, Option<String>, bool, Option<bool>, Option<Vec<String>>, Option<Vec<String>>);
    fn old_patch(body: &[u8]) -> ApiResult<OldPatch> {
        let v = parse_json_body(body)?;
        let o = body_obj(&v)?.clone();
        let days = b_int(&o, "days")?;
        let password = b_str(&o, "password", false, PW_MAX)?;
        let allow_download = b_bool(&o, "allow_download")?;
        let keep = str_list(&o, "asset_ids", MAX_ASSETS)?;
        let add = str_list(&o, "add_asset_ids", MAX_ASSETS)?;
        Ok((days, o.contains_key("days"), password, o.contains_key("password"), allow_download, keep, add))
    }
    fn old_unlock(body: &[u8]) -> ApiResult<String> {
        let v = parse_json_body(body)?;
        let o = body_obj(&v)?;
        Ok(b_str(o, "password", true, PW_MAX)?.unwrap_or_default())
    }
    fn d(e: ApiError) -> String {
        format!("{} {}", e.status.as_u16(), e.detail)
    }
    fn bodies() -> Vec<String> {
        let many: Vec<String> = (0..201).map(|i| format!("\"{i}\"")).collect();
        let mut v: Vec<String> = [
            r#"{}"#, r#"[]"#, r#"{"#, r#"null"#,
            r#"{"kind":"assets","asset_ids":["a","b"]}"#,
            r#"{"kind":"album","album_id":3,"days":7,"allow_download":false,"title":"t","password":"pw"}"#,
            r#"{"kind":"album","album_id":"3","days":"7","allow_download":"no"}"#,
            r#"{"kind":"album","album_id":3.0,"days":null,"allow_download":null,"password":null}"#,
            r#"{"kind":"album","album_id":3.5}"#,
            r#"{"kind":"album","album_id":"x"}"#,
            r#"{"kind":"album","album_id":true}"#,
            r#"{"kind":"album","days":[1]}"#,
            r#"{"kind":"album","allow_download":"maybe"}"#,
            r#"{"kind":"album","allow_download":2}"#,
            r#"{"kind":"album","allow_download":1}"#,
            r#"{"kind":1}"#, r#"{"kind":null}"#, r#"{"title":"t"}"#,
            r#"{"kind":"album","title":null}"#, r#"{"kind":"album","title":5}"#,
            r#"{"kind":"album","password":5}"#,
            r#"{"kind":"album","asset_ids":"x"}"#, r#"{"kind":"album","asset_ids":[1]}"#, r#"{"kind":"album","asset_ids":null}"#,
            r#"{"kind":"album","extra":1}"#,
            r#"{"days":null}"#, r#"{"days":5,"password":null}"#, r#"{"password":""}"#, r#"{"password":"p"}"#,
            r#"{"add_asset_ids":["a"],"asset_ids":["b"]}"#, r#"{"add_asset_ids":3}"#,
            r#"{"allow_download":true}"#,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        v.push(format!(r#"{{"kind":"assets","asset_ids":[{}]}}"#, many.join(",")));
        v.push(format!(r#"{{"add_asset_ids":[{}]}}"#, many.join(",")));
        v.push(format!(r#"{{"kind":"album","title":"{}"}}"#, "t".repeat(81)));
        v.push(format!(r#"{{"kind":"album","password":"{}"}}"#, "p".repeat(PW_MAX + 1)));
        v
    }

    #[test]
    fn create_matches_old() {
        for c in bodies() {
            match (old_create(c.as_bytes()), parse_body::<CreateLinkReq>(c.as_bytes())) {
                (Ok(o), Ok(n)) => {
                    assert_eq!(o, (n.kind, n.asset_ids.unwrap_or_default(), n.album_id, n.days, n.allow_download.unwrap_or(true), n.title, n.password), "{c}")
                }
                (Err(o), Err(n)) => assert_eq!(d(o), d(n), "{c}"),
                (o, n) => panic!("{c}: old ok={} new ok={}", o.is_ok(), n.is_ok()),
            }
        }
    }

    #[test]
    fn patch_matches_old() {
        for c in bodies() {
            match (old_patch(c.as_bytes()), parse_body::<PatchLinkReq>(c.as_bytes())) {
                (Ok(o), Ok(n)) => {
                    let got = (n.days.flatten(), n.days.is_some(), n.password.clone().flatten(), n.password.is_some(), n.allow_download, n.asset_ids, n.add_asset_ids);
                    assert_eq!(o, got, "{c}");
                }
                (Err(o), Err(n)) => assert_eq!(d(o), d(n), "{c}"),
                (o, n) => panic!("{c}: old ok={} new ok={}", o.is_ok(), n.is_ok()),
            }
        }
    }

    #[test]
    fn unlock_matches_old() {
        for c in bodies() {
            match (old_unlock(c.as_bytes()), parse_body::<UnlockReq>(c.as_bytes())) {
                (Ok(o), Ok(n)) => assert_eq!(o, n.password, "{c}"),
                (Err(o), Err(n)) => assert_eq!(d(o), d(n), "{c}"),
                (o, n) => panic!("{c}: old ok={} new ok={}", o.is_ok(), n.is_ok()),
            }
        }
    }
}
