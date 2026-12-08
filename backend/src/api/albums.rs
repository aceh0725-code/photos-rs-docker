//! 앨범 (예전 api/albums.py). 직접 고른 항목 · 조건 · 공유를 한 앨범에서 함께 쓴다.
//!
//! - 기본은 거부. 멤버가 아니거나 앨범에 없는 자산은 존재 여부도 알려 주지 않는다 (모두 같은 404).
//! - 공유 앨범 접근은 앨범 권한(멤버 + 항목/승인된 조건)으로 제한한다. 공유받은 사람의 DSM 폴더 ACL은 요구하지 않는다.
//! - 조건은 만든 뒤 pending 이고, 주인이 미리보기 숫자를 확인하고 승인해야 효력이 생긴다.
//! - 앨범 경로의 상세 정보는 파일 이름·폴더·위치를 뺀다 (주인 본인 제외, 위치는 조건이 허용한 경우만).
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use axum::extract::Path;
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use serde::de::{Deserializer, Error as _};
use serde::Deserialize;
use serde_json::{json, Map, Value as J};
use uuid::Uuid;

use super::folders as fv;
use super::media;
use super::timeline::{decode_cursor, encode_cursor};
use super::AppState;
use crate::db::{self, Arg, Db, RowExt};
use crate::req::{lenient_bool, lenient_int, opt_str_max, parse_body, str_max};
use crate::sessions::AppSession;
use crate::util::{iso_z, iso_z_opt};
use crate::web::*;

mod body;
use body::*;

mod history_media;
use history_media::*;

// 0.85.4: 앨범 200 → 10000, 멤버 50 → 1000, 자동 앨범 조건 20 → 1000 (사용자 요청)
const MAX_ALBUMS: i64 = 10000;
const MAX_MEMBERS: i64 = 1000;
const MAX_SCOPES: i64 = 1000;
const MAX_MANUAL: i64 = 20000;
const MAX_BATCH: usize = 200;
const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];

const CACHE_TTL: f64 = 120.0;
const ITEM_TIMEOUT_MS: i64 = 6000;
const LIST_BUDGET: f64 = 25.0;
const CACHE_MAX: usize = 300;

static GEN: AtomicU64 = AtomicU64::new(0);
static CACHE: LazyLock<Mutex<HashMap<(String, u64), (Instant, J)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn gen() -> u64 {
    GEN.load(Ordering::SeqCst)
}

fn cget(key: &str) -> Option<J> {
    let c = CACHE.lock().unwrap();
    c.get(&(key.to_string(), gen())).filter(|h| h.0.elapsed().as_secs_f64() < CACHE_TTL).map(|h| h.1.clone())
}

fn cput(key: String, body: J) {
    let mut c = CACHE.lock().unwrap();
    let g = gen();
    c.insert((key, g), (Instant::now(), body));
    if c.len() > CACHE_MAX {
        let stale: Vec<(String, u64)> = c.iter().filter(|(k, v)| v.0.elapsed().as_secs_f64() >= CACHE_TTL || k.1 != g).map(|(k, _)| k.clone()).collect();
        if stale.is_empty() {
            if let Some(k) = c.keys().next().cloned() {
                c.remove(&k);
            }
        } else {
            for k in stale {
                c.remove(&k);
            }
        }
    }
}

pub fn reset_cache() {
    let mut c = CACHE.lock().unwrap();
    GEN.fetch_add(1, Ordering::SeqCst);
    c.clear();
}

// ---------------------------------------------------------------- 보이는 항목 계산 (미리보기와 적용이 같은 SQL)

/// 0.83.0: 카메라·태그 조건 (비어 있으면 통과). `id` 는 그 질의에서 사진 번호를 가리키는 식
macro_rules! extra_cond {
    ($id:literal) => {
        concat!(
            " AND (sc.camera IS NULL OR EXISTS (SELECT 1 FROM asset_metadata cm WHERE cm.asset_id = ", $id, " AND cm.camera_model = sc.camera))",
            " AND (sc.tag_id IS NULL OR EXISTS (SELECT 1 FROM asset_tags ct WHERE ct.asset_id = ", $id, " AND ct.tag_id = sc.tag_id))"
        )
    };
}
pub(crate) use extra_cond;

const SC_ALBUM: &str = "sc AS (SELECT id, folder_id, include_subfolders, media_types, date_from, date_to, allow_motion, share_gps, camera, tag_id \
FROM album_scopes WHERE album_id = %(aid)s AND status = 'approved')";
const SC_PREVIEW: &str = "sc AS (SELECT 0::bigint AS id, %(pf)s::bigint AS folder_id, %(pinc)s::boolean AS include_subfolders, %(ptypes)s::text[] AS media_types, \
%(pdf)s::timestamptz AS date_from, %(pdt)s::timestamptz AS date_to, %(pmo)s::boolean AS allow_motion, %(pgps)s::boolean AS share_gps, \
%(pcam)s::text AS camera, %(ptag)s::bigint AS tag_id)";
const SUB: &str = "sub(scope_id, id) AS (SELECT id, folder_id FROM sc UNION ALL SELECT s.scope_id, f.id FROM sub s \
JOIN sc ON sc.id = s.scope_id AND sc.include_subfolders JOIN folders f ON f.parent_id = s.id AND f.missing_at IS NULL)";

fn match_(extra: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM sub JOIN sc ON sc.id = sub.scope_id WHERE sub.id = a.folder_id AND a.media_type = ANY(sc.media_types) \
         AND (sc.date_from IS NULL OR a.effective_time >= sc.date_from) AND (sc.date_to IS NULL OR a.effective_time < sc.date_to){cond}{extra})",
        cond = extra_cond!("a.id")
    )
}

const VISIBLE: &str = "a.status IN ('active', 'processing') AND NOT a.motion_hidden AND a.media_type IN ('image', 'video')";

fn in_album() -> String {
    format!(
        "(EXISTS (SELECT 1 FROM album_assets x WHERE x.album_id = %(aid)s AND x.asset_id = a.id AND x.reason = 'manual') OR \
         ({} AND NOT EXISTS (SELECT 1 FROM album_assets x WHERE x.album_id = %(aid)s AND x.asset_id = a.id AND x.reason = 'excluded')))",
        match_("")
    )
}

fn motion_ok() -> String {
    format!("(%(owner)s OR {})", match_(" AND sc.allow_motion"))
}

fn gps_ok() -> String {
    match_(" AND sc.share_gps")
}

const CAND: &str = concat!("cand AS (SELECT x.asset_id AS id FROM album_assets x WHERE x.album_id = %(aid)s AND x.reason = 'manual' \
UNION SELECT v.asset_id FROM sub JOIN sc ON sc.id = sub.scope_id JOIN asset_vis v ON v.folder_id = sub.id AND v.media_type = ANY(sc.media_types) \
AND (sc.date_from IS NULL OR v.t >= sc.date_from) AND (sc.date_to IS NULL OR v.t < sc.date_to)", extra_cond!("v.asset_id"), " \
WHERE NOT EXISTS (SELECT 1 FROM album_assets e WHERE e.album_id = %(aid)s AND e.asset_id = v.asset_id AND e.reason = 'excluded'))");
const V_ASSET: &str = "JOIN asset_vis v ON v.asset_id = c.id AND v.media_type IN ('image', 'video')";

pub fn items_sql(cursor: &str) -> String {
    format!(
        "WITH RECURSIVE {SC_ALBUM}, {SUB}, {CAND}, \
         page AS (SELECT v.asset_id, v.t FROM cand c {V_ASSET} WHERE true {cursor} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(n)s) \
         SELECT a.id, a.media_type, a.width, a.height, a.effective_time, m.duration_seconds, \
         to_hex(hashtext(a.file_size::text || ':' || a.mtime_ns::text)), \
         (a.media_type = 'image' AND a.motion_status = 'supported' AND {mo} \
          AND (a.motion_source = 'embedded_range' OR EXISTS (SELECT 1 FROM assets x WHERE x.id = a.motion_asset_id AND x.status IN ('active', 'processing')))), \
         a.placeholder, a.filename, a.file_size, CASE WHEN a.source_type = 'home' THEN split_part(a.relative_path, '/', 1) END \
         FROM page p JOIN assets a ON a.id = p.asset_id LEFT JOIN asset_metadata m ON m.asset_id = a.id \
         ORDER BY p.t DESC, p.asset_id DESC",
        mo = motion_ok()
    )
}

/// 0.88.1: 지도 앨범 거르기. 이 앨범에 든 사진 가운데 보는 사람에게 위치를 내줄 수 있는 것의 번호.
/// 앨범 주인은 모두, 그 밖의 멤버는 자기 폴더 권한으로 볼 수 있는 사진이거나 위치 공유(share_gps)를 켠 조건으로 들어온 사진만
/// (앨범 사진 정보에서 위치를 지우는 규칙과 같다). 매개변수: aid, uid, stale, owner
pub fn map_ids_sql() -> String {
    format!(
        "(WITH RECURSIVE {SC_ALBUM}, {SUB}, {CAND} SELECT c.id FROM cand c JOIN assets a ON a.id = c.id          WHERE %(owner)s OR EXISTS (SELECT 1 FROM user_folder_access fu WHERE fu.folder_id = a.folder_id AND fu.user_id = %(uid)s AND fu.allowed          AND fu.checked_at > now() - make_interval(secs => %(stale)s::float8)) OR {})",
        gps_ok()
    )
}

pub fn count_sql() -> String {
    format!("WITH RECURSIVE {SC_ALBUM}, {SUB}, {CAND} SELECT count(*) FROM cand c {V_ASSET}")
}

pub fn gate_sql() -> String {
    format!(
        "WITH RECURSIVE {SC_ALBUM}, {SUB} \
         SELECT a.media_type, (a.media_type = 'image' AND a.motion_status = 'supported' AND {}), {} \
         FROM assets a WHERE a.id = %(asset)s AND {VISIBLE} AND {}",
        motion_ok(),
        gps_ok(),
        in_album()
    )
}

fn preview_sql() -> String {
    format!(
        "WITH RECURSIVE {SC_PREVIEW}, {SUB} \
         SELECT count(*) FILTER (WHERE v.media_type = 'image'), count(*) FILTER (WHERE v.media_type = 'video'), \
         count(*) FILTER (WHERE m.gps_latitude IS NOT NULL), \
         count(*) FILTER (WHERE a.motion_status = 'supported'), \
         min(v.t), max(v.t), count(DISTINCT v.folder_id) \
         FROM sub JOIN sc ON sc.id = sub.scope_id JOIN asset_vis v ON v.folder_id = sub.id \
         JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
         JOIN assets a ON a.id = v.asset_id LEFT JOIN asset_metadata m ON m.asset_id = a.id \
         WHERE v.media_type = ANY(sc.media_types) AND v.media_type IN ('image', 'video') \
         AND (sc.date_from IS NULL OR v.t >= sc.date_from) AND (sc.date_to IS NULL OR v.t < sc.date_to){cond}",
        cond = extra_cond!("v.asset_id")
    )
}

const SCOPE_SELECT: &str = "SELECT s.id, s.folder_id, s.include_subfolders, s.media_types, s.date_from, s.date_to, s.allow_motion, s.share_gps, s.status, \
s.approved_count, s.approved_at, cu.dsm_account, \
(SELECT CASE WHEN f.relative_path = '' THEN f.source_key ELSE regexp_replace(f.relative_path, '^.*/', '') END FROM folders f WHERE f.id = s.folder_id), \
s.camera, (SELECT t.name FROM tags t WHERE t.id = s.tag_id) \
FROM album_scopes s LEFT JOIN users cu ON cu.id = s.created_by";

// ---------------------------------------------------------------- 공통

pub fn routes() -> Router {
    Router::new()
        .route("/api/albums", get(list_albums).post(create_album))
        .route("/api/albums/{aid}", get(album_detail).patch(patch_album).delete(delete_album))
        .route("/api/albums/{aid}/items", get(album_items).post(add_items))
        .route("/api/albums/{aid}/items/remove", post(remove_items))
        .route("/api/albums/{aid}/cover", axum::routing::put(set_cover))
        .route("/api/albums/{aid}/pin", axum::routing::put(set_pin))
        .route("/api/albums/{aid}/members", post(invite))
        .route("/api/albums/{aid}/members/candidates", get(invite_candidates))
        .route("/api/albums/{aid}/members/lookup", get(lookup_account))
        .route("/api/albums/{aid}/invitations/{iid}", axum::routing::delete(revoke_invitation))
        .route("/api/albums/invitations/{iid}/{action}", post(answer_invitation))
        .route("/api/albums/{aid}/members/{who}", axum::routing::patch(set_role).delete(remove_member))
        .route("/api/albums/{aid}/scopes", post(create_scope))
        .route("/api/albums/{aid}/scopes/{sid}/preview", get(scope_preview))
        .route("/api/albums/{aid}/scopes/{sid}/approve", post(approve_scope))
        .route("/api/albums/{aid}/scopes/{sid}/revoke", post(revoke_scope))
        .route("/api/albums/{aid}/audit", get(audit))
        .route("/api/albums/{aid}/assets/{asset_id}/thumbnail", get(a_thumbnail))
        .route("/api/albums/{aid}/assets/{asset_id}/mid", get(a_mid))
        .route("/api/albums/{aid}/assets/{asset_id}/preview", get(a_preview))
        .route("/api/albums/{aid}/assets/{asset_id}/video", get(a_video).head(a_video))
        .route("/api/albums/{aid}/assets/{asset_id}/motion", get(a_motion).head(a_motion))
        .route("/api/albums/{aid}/assets/{asset_id}/info", get(a_info))
        .route("/api/albums/{aid}/assets/{asset_id}/environment", get(a_environment))
}

/// 경로의 앨범·초대·조건 번호 (1 이상 2^63 미만, 아니면 422)
fn id_of(s: &str) -> ApiResult<i64> {
    match s.trim().parse::<i64>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err(ApiError::unprocessable("invalid id")),
    }
}

fn ok(body: J) -> ApiResult {
    Ok(json_with(&body, &NO_STORE))
}

fn ok_status(status: u16, body: J) -> ApiResult {
    let mut r = json_status(status, &body);
    set_header(&mut r, "Cache-Control", "private, no-store");
    Ok(r)
}

fn no_content_ns() -> ApiResult {
    let mut r = no_content();
    set_header(&mut r, "Cache-Control", "private, no-store");
    Ok(r)
}

fn nf() -> ApiError {
    ApiError::not_found()
}

fn write_check(ctx: &Ctx) -> ApiResult<()> {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    reset_cache();
    Ok(())
}

async fn audit_log(conn: &Db, album_id: i64, name: Option<&str>, actor: i64, action: &str, detail: J) -> Result<(), db::DbError> {
    conn.exec(
        "INSERT INTO album_audit_logs (album_id, album_name, actor_id, action, detail) VALUES (%s, %s, %s, %s, %s::jsonb)",
        crate::args![album_id, name.map(|s| s.to_string()), actor, action, Arg::Json(detail)],
    )
    .await?;
    Ok(())
}

pub async fn role_of(conn: &Db, aid: i64, uid: i64) -> ApiResult<Option<String>> {
    Ok(conn.q1("SELECT role FROM album_members WHERE album_id = %s AND user_id = %s", crate::args![aid, uid]).await?.map(|r| r.s(0)))
}

/// 멤버가 아니면 404 (앨범이 있는지 알려 주지 않는다), 멤버지만 권한이 모자라면 403.
async fn need(conn: &Db, aid: i64, uid: i64, roles: &[&str]) -> ApiResult<String> {
    let Some(role) = role_of(conn, aid, uid).await? else { return Err(nf()) };
    if !roles.is_empty() && !roles.contains(&role.as_str()) {
        return Err(ApiError::new(403, "forbidden"));
    }
    Ok(role)
}

fn params(st: &AppState, s: &AppSession, aid: i64, role: &str) -> Vec<(&'static str, Arg)> {
    vec![
        ("aid", aid.into()),
        ("uid", s.user_id.into()),
        ("stale", st.settings.authz_list_max_stale_seconds.into()),
        ("owner", (role == "owner").into()),
    ]
}

/// 보는 사람의 DSM 폴더 권한. 판정하지 못하면 거부.
async fn can_see_folder(ctx: &Ctx, s: &AppSession, fid: i64) -> ApiResult<bool> {
    let conn = ctx.db().await?;
    media::folder_allowed(ctx, &conn, s, fid).await
}

// ---------------------------------------------------------------- 목록·만들기·상세

async fn list_albums(ctx: Ctx) -> ApiResult {
    let lite = ctx.q_bool("lite", false)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    ok(list_body(&ctx.st, &s, lite).await?)
}

/// lite: 개수·표지 계산 없이 이름과 역할만 바로 돌려준다.
/// 대표 사진 한 장: 고른 사진이 지금도 앨범에 있고 보이면 그것, 아니면 가장 최근 것
async fn cover_row(conn: &Db, p: &[(&'static str, Arg)], chosen: Option<Uuid>, first_sql: &str) -> Result<Option<tokio_postgres::Row>, db::DbError> {
    let mut p = p.to_vec();
    p.push(("n", 1i64.into()));
    if let Some(id) = chosen {
        let mut q = p.clone();
        q.push(("cover", id.into()));
        if let Some(r) = conn.qn1(&items_sql("AND v.asset_id = %(cover)s"), q).await? {
            return Ok(Some(r));
        }
    }
    conn.qn1(first_sql, p).await
}

fn cover_json(c: &tokio_postgres::Row) -> J {
    json!({"id": c.uuid(0).to_string(), "ver": c.v(6).to_json(), "placeholder": ph_url(c.obytes(8))})
}

pub async fn list_body(st: &AppState, s: &AppSession, lite: bool) -> ApiResult<J> {
    let key = format!("list|{}", s.user_id);
    if let Some(hit) = cget(&key) {
        return Ok(hit);
    }
    let g = gen();
    let (rows, inv) = {
        let conn = db::get(&st.pool).await?;
        let rows = conn
            .q(
                "SELECT al.id, al.name, al.description, m.role, ou.dsm_account, al.updated_at, \
                 (SELECT count(*) FROM album_members x WHERE x.album_id = al.id), \
                 (SELECT count(*) FROM album_scopes s WHERE s.album_id = al.id AND s.status = 'approved'), m.pinned, al.cover_asset_id \
                 FROM albums al JOIN album_members m ON m.album_id = al.id AND m.user_id = %s JOIN users ou ON ou.id = al.owner_id \
                 ORDER BY m.pinned DESC, al.updated_at DESC, al.id DESC LIMIT %s",
                crate::args![s.user_id, MAX_ALBUMS],
            )
            .await?;
        let inv = conn
            .q(
                "SELECT i.id, i.album_id, al.name, i.role, ou.dsm_account FROM album_invitations i JOIN albums al ON al.id = i.album_id \
                 JOIN users ou ON ou.id = al.owner_id WHERE i.invitee_account = %s AND i.status = 'pending' ORDER BY i.id DESC LIMIT 50",
                crate::args![s.account.to_lowercase()],
            )
            .await?;
        (rows, inv)
    };
    let mut out = Vec::new();
    let mut partial = false;
    let t0 = Instant::now();
    let csql = count_sql();
    let isql = items_sql("");
    {
        let mut conn = db::get(&st.pool).await?;
        for r in &rows {
            let role = r.s(3);
            let mut n: Option<i64> = None;
            let mut cov: Option<tokio_postgres::Row> = None;
            if !lite && t0.elapsed().as_secs_f64() < LIST_BUDGET {
                let p = params(st, s, r.i64(0), &role);
                let res = crate::tx!(conn, {
                    conn.exec(&format!("SET LOCAL statement_timeout = {ITEM_TIMEOUT_MS}"), vec![]).await?;
                    let c = conn.qn1(&csql, p.clone()).await?.map(|x| x.i64(0)).unwrap_or(0);
                    let cv = if c > 0 { cover_row(&conn, &p, r.ouuid(9), &isql).await? } else { None };
                    Ok((c, cv))
                });
                match res {
                    Ok((c, cv)) => {
                        n = Some(c);
                        cov = cv;
                    }
                    Err(e) if db::is_query_canceled(&e) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            if n.is_none() {
                partial = true;
            }
            let members = r.i64(6);
            out.push(json!({
                "id": r.i64(0), "name": r.s(1), "description": r.v(2).to_json(), "role": role, "owner": r.s(4),
                "updated_at": iso_z(&r.ts(5)), "members": members, "shared": members > 1, "conditions": r.i64(7),
                "count": n,
                "pinned": r.bool(8),
                "cover": cov.map(|c| cover_json(&c)),
            }));
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if (partial && !lite) || ms > 1500.0 {
        tracing::warn!("slow albums list: {ms:.0}ms albums={} partial={}", rows.len(), if partial { "True" } else { "False" });
    }
    let invs: Vec<J> = inv.iter().map(|i| json!({"id": i.i64(0), "album_id": i.i64(1), "name": i.s(2), "role": i.s(3), "from": i.s(4)})).collect();
    let body = json!({"albums": out, "invitations": invs});
    if g == gen() && !partial {
        cput(key, body.clone());
    }
    Ok(body)
}

async fn create_album(ctx: Ctx, body: Bytes) -> ApiResult {
    let CreateAlbumReq { name, description } = parse_body(&body)?;
    write_check(&ctx)?;
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let n = conn.q1("SELECT count(*) FROM albums WHERE owner_id = %s", crate::args![s.user_id]).await?.map(|r| r.i64(0)).unwrap_or(0);
    if n >= MAX_ALBUMS {
        return Err(ApiError::new(409, "too many albums"));
    }
    let aid = crate::tx!(conn, {
        let aid = conn
            .q1("INSERT INTO albums (owner_id, name, description) VALUES (%s, %s, %s) RETURNING id", crate::args![s.user_id, name.clone(), description.clone()])
            .await?
            .map(|r| r.i64(0))
            .unwrap_or(0);
        conn.exec("INSERT INTO album_members (album_id, user_id, role, added_by) VALUES (%s, %s, 'owner', %s)", crate::args![aid, s.user_id, s.user_id]).await?;
        audit_log(&conn, aid, Some(&name), s.user_id, "album.create", json!({})).await?;
        Ok(aid)
    })?;
    ok_status(201, json!({"id": aid, "name": name}))
}

fn scope_json(r: &tokio_postgres::Row, role: &str) -> J {
    json!({
        "id": r.i64(0), "folder_id": r.i64(1), "folder": if role == "owner" { r.v(12).to_json() } else { J::Null },
        "include_subfolders": r.bool(2), "media_types": r.v(3).to_json(),
        "date_from": iso_z_opt(r.ots(4)), "date_to": iso_z_opt(r.ots(5)),
        "allow_motion": r.bool(6), "share_gps": r.bool(7), "status": r.s(8), "approved_count": r.v(9).to_json(),
        "approved_at": iso_z_opt(r.ots(10)), "created_by": r.v(11).to_json(),
        "camera": r.v(13).to_json(), "tag": if role == "owner" || role == "editor" { r.v(14).to_json() } else { J::Null },
    })
}

async fn album_detail(Path(aid): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let role = need(&conn, aid, s.user_id, &[]).await?;
    let Some(al) = conn
        .q1(
            "SELECT al.id, al.name, al.description, ou.dsm_account, al.created_at, al.cover_asset_id, \
             COALESCE((SELECT m.pinned FROM album_members m WHERE m.album_id = al.id AND m.user_id = %s), false) \
             FROM albums al JOIN users ou ON ou.id = al.owner_id WHERE al.id = %s",
            crate::args![s.user_id, aid],
        )
        .await?
    else {
        return Err(nf());
    };
    let mut body = json!({"id": al.i64(0), "name": al.s(1), "description": al.v(2).to_json(), "owner": al.s(3), "role": role, "created_at": iso_z(&al.ts(4))});
    // 0.62.0: 앨범 머리의 참여자 뱃지용. 역할과 상관없이 참여자(소유자 포함) 계정을 준다
    let parts: Vec<J> = conn
        .q(
            "SELECT u.dsm_account, m.role FROM album_members m JOIN users u ON u.id = m.user_id WHERE m.album_id = %s \
             ORDER BY (m.role = 'owner') DESC, u.dsm_account",
            crate::args![aid],
        )
        .await?
        .iter()
        .map(|r| json!({"account": r.s(0), "role": r.s(1)}))
        .collect();
    body["participants"] = J::Array(parts);
    body["pinned"] = json!(al.bool(6));
    // 고른 대표 사진이 있을 때만 준다 (없으면 화면이 지금처럼 첫 사진을 쓴다)
    if let Some(cid) = al.ouuid(5) {
        let mut p = params(&ctx.st, &s, aid, &role);
        p.push(("n", 1i64.into()));
        p.push(("cover", cid.into()));
        if let Some(r) = conn.qn1(&items_sql("AND v.asset_id = %(cover)s"), p).await? {
            body["cover"] = cover_json(&r);
        }
    }
    if role == "owner" || role == "editor" {
        let members: Vec<J> = conn
            .q(
                "SELECT u.id, u.dsm_account, m.role FROM album_members m JOIN users u ON u.id = m.user_id WHERE m.album_id = %s \
                 ORDER BY (m.role = 'owner') DESC, u.dsm_account",
                crate::args![aid],
            )
            .await?
            .iter()
            .map(|r| json!({"user_id": r.i64(0), "account": r.s(1), "role": r.s(2)}))
            .collect();
        let invs: Vec<J> = conn
            .q("SELECT id, invitee_account, role FROM album_invitations WHERE album_id = %s AND status = 'pending' ORDER BY id", crate::args![aid])
            .await?
            .iter()
            .map(|r| json!({"id": r.i64(0), "account": r.s(1), "role": r.s(2)}))
            .collect();
        let scopes: Vec<J> = conn
            .q(&format!("{SCOPE_SELECT} WHERE s.album_id = %s AND s.status <> 'revoked' ORDER BY s.id"), crate::args![aid])
            .await?
            .iter()
            .map(|r| scope_json(r, &role))
            .collect();
        body["members"] = J::Array(members);
        body["invitations"] = J::Array(invs);
        body["scopes"] = J::Array(scopes);
    }
    ok(body)
}

async fn patch_album(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let PatchAlbumReq { name, description } = parse_body(&body)?;
    write_check(&ctx)?;
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    crate::tx!(conn, {
        conn.exec(
            "UPDATE albums SET name = COALESCE(%s, name), description = COALESCE(%s, description), updated_at = now() WHERE id = %s",
            crate::args![name.clone(), description.clone(), aid],
        )
        .await?;
        audit_log(&conn, aid, name.as_deref(), s.user_id, "album.update", json!({"renamed": name.is_some()})).await?;
        Ok(())
    })?;
    ok(json!({"ok": true}))
}

/// 대표 사진 고르기 (주인·편집자). 앨범에 보이는 사진만 고를 수 있다.
async fn set_cover(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let CoverReq { asset_id } = parse_body(&body)?;
    write_check(&ctx)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let role = need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    if let Some(id) = asset_id {
        let mut p = params(&ctx.st, &s, aid, &role);
        p.push(("n", 1i64.into()));
        p.push(("cover", id.into()));
        if conn.qn1(&items_sql("AND v.asset_id = %(cover)s"), p).await?.is_none() {
            return Err(nf());
        }
    }
    conn.exec("UPDATE albums SET cover_asset_id = %s WHERE id = %s", crate::args![asset_id, aid]).await?;
    reset_cache();
    ok(json!({"ok": true}))
}

/// 앨범 목록 위에 고정 (계정마다, 보기만 하는 멤버도)
async fn set_pin(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let PinReq { pinned } = parse_body(&body)?;
    write_check(&ctx)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &[]).await?;
    conn.exec("UPDATE album_members SET pinned = %s WHERE album_id = %s AND user_id = %s", crate::args![pinned, aid, s.user_id]).await?;
    reset_cache();
    ok(json!({"ok": true}))
}

/// 앨범 기록만 지운다. 사진·동영상 파일과 자산 행은 건드리지 않는다.
async fn delete_album(Path(aid): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    write_check(&ctx)?;
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner"]).await?;
    crate::tx!(conn, {
        let name = conn.q1("SELECT name FROM albums WHERE id = %s", crate::args![aid]).await?.map(|r| r.s(0));
        audit_log(&conn, aid, name.as_deref(), s.user_id, "album.delete", json!({})).await?;
        conn.exec("DELETE FROM albums WHERE id = %s", crate::args![aid]).await?;
        Ok(())
    })?;
    no_content_ns()
}

// ---------------------------------------------------------------- 항목

async fn album_items(Path(aid): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|c| c.chars().count() > 200).unwrap_or(false) {
        return Err(ApiError::unprocessable("cursor: too long"));
    }
    let limit = ctx.q_int_range("limit", 100, 1, 500)?;
    let after = match &cursor {
        Some(c) if !c.is_empty() => Some(decode_cursor(c)?),
        _ => None,
    };
    let (s, role) = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        let role = need(&conn, aid, s.user_id, &[]).await?;
        (s, role)
    };
    ok(items_body(&ctx.st, &s, aid, &role, after, cursor.as_deref(), limit).await?)
}

pub async fn items_body(st: &AppState, s: &AppSession, aid: i64, role: &str, after: Option<(DateTime<Utc>, Uuid)>, cursor: Option<&str>, limit: i64) -> ApiResult<J> {
    let key = format!("items|{}|{aid}|{}|{limit}", s.user_id, cursor.unwrap_or(""));
    if let Some(hit) = cget(&key) {
        return Ok(hit);
    }
    let g = gen();
    let mut p = params(st, s, aid, role);
    p.push(("n", (limit + 1).into()));
    let mut clause = "";
    if let Some((t, id)) = after {
        clause = "AND (v.t, v.asset_id) < (%(after_t)s, %(after_id)s)";
        p.push(("after_t", t.into()));
        p.push(("after_id", id.into()));
    }
    let (rows, total) = {
        let conn = db::get(&st.pool).await?;
        let rows = conn.qn(&items_sql(clause), p.clone()).await?;
        let total = if after.is_none() { conn.qn1(&count_sql(), p.clone()).await?.map(|r| J::from(r.i64(0))).unwrap_or(J::Null) } else { J::Null };
        (rows, total)
    };
    let more = rows.len() as i64 > limit;
    let page = &rows[..rows.len().min(limit as usize)];
    let items: Vec<J> = page
        .iter()
        .map(|r| {
            let kind = r.s(1);
            json!({
                "id": r.uuid(0).to_string(), "type": kind, "width": r.v(2).to_json(), "height": r.v(3).to_json(),
                "taken_at": iso_z(&r.ts(4)), "duration": if kind == "video" { r.v(5).to_json() } else { J::Null },
                "ver": r.v(6).to_json(), "motion": r.bool(7), "placeholder": ph_url(r.obytes(8)),
                "name": r.os(9), "size": r.oi64(10), "owner": r.os(11),
            })
        })
        .collect();
    let next = if more { page.last().map(|r| J::String(encode_cursor(&r.ts(4), &r.uuid(0)))).unwrap_or(J::Null) } else { J::Null };
    let body = json!({"items": items, "next_cursor": next, "complete": true, "total": total, "role": role});
    if g == gen() {
        cput(key, body.clone());
    }
    Ok(body)
}

/// 직접 고른 항목 추가. 추가하는 사람이 그 사진을 볼 수 있어야 한다 (DSM 폴더 권한). 못 보는 것은 조용히 건너뛴다.
async fn add_items(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let IdsReq { asset_ids: ids } = parse_body(&body)?;
    write_check(&ctx)?;
    let st = ctx.st.clone();
    let (s, rows) = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
        let rows = conn
            .q(
                "SELECT id, folder_id FROM assets WHERE id = ANY(%s::uuid[]) AND status IN ('active', 'processing') AND NOT motion_hidden \
                 AND media_type IN ('image', 'video')",
                crate::args![ids.clone()],
            )
            .await?;
        (s, rows)
    };
    let mut folders: Vec<i64> = rows.iter().map(|r| r.i64(1)).collect::<HashSet<_>>().into_iter().collect();
    folders.sort();
    let mut allowed: HashSet<i64> = HashSet::new();
    let mut unknown = Vec::new();
    {
        let conn = ctx.db().await?;
        for f in folders {
            match st.authz.quick_decision(&conn, &s, f, None).await {
                Some(true) => {
                    allowed.insert(f);
                }
                None => unknown.push(f),
                _ => {}
            }
        }
    }
    if !unknown.is_empty() {
        for (f, v) in fv::resolve_many(&st, &s, &unknown).await {
            if v == Some(true) {
                allowed.insert(f);
            }
        }
    }
    let okids: Vec<Uuid> = rows.iter().filter(|r| allowed.contains(&r.i64(1))).map(|r| r.uuid(0)).collect();
    let mut conn = ctx.db().await?;
    let cnt = conn.q1("SELECT count(*) FROM album_assets WHERE album_id = %s AND reason = 'manual'", crate::args![aid]).await?.map(|r| r.i64(0)).unwrap_or(0);
    if cnt + okids.len() as i64 > MAX_MANUAL {
        return Err(ApiError::new(409, "too many items"));
    }
    // 이미 직접 담겨 있던 항목은 빼고, 이번에 새로 담긴 것만 돌려준다 (클라이언트의 "되돌리기"가 이 목록만 빼도록)
    let had: HashSet<Uuid> = if okids.is_empty() {
        HashSet::new()
    } else {
        conn.q(
            "SELECT asset_id FROM album_assets WHERE album_id = %s AND reason = 'manual' AND asset_id = ANY(%s::uuid[])",
            crate::args![aid, okids.clone()],
        )
        .await?
        .iter()
        .map(|r| r.uuid(0))
        .collect()
    };
    let new_ids: Vec<String> = okids.iter().filter(|u| !had.contains(*u)).map(|u| u.to_string()).collect();
    if !okids.is_empty() {
        let n = okids.len();
        crate::tx!(conn, {
            conn.exec(
                "INSERT INTO album_assets (album_id, asset_id, reason, added_by) SELECT %s, x, 'manual', %s FROM unnest(%s::uuid[]) x \
                 ON CONFLICT (album_id, asset_id) DO UPDATE SET reason = 'manual', added_by = EXCLUDED.added_by, added_at = now()",
                crate::args![aid, s.user_id, okids.clone()],
            )
            .await?;
            conn.exec("UPDATE albums SET updated_at = now() WHERE id = %s", crate::args![aid]).await?;
            audit_log(&conn, aid, None, s.user_id, "items.add", json!({"count": n})).await?;
            Ok(())
        })?;
    }
    ok(json!({"added": okids.len(), "skipped": ids.len() - okids.len(), "new_ids": new_ids}))
}

/// 앨범에서 빼기. 직접 넣은 항목은 기록을 지우고, 조건으로 들어온 항목은 '뺀 항목'으로 기록한다. 파일은 그대로다.
async fn remove_items(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let IdsReq { asset_ids: ids } = parse_body(&body)?;
    write_check(&ctx)?;
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let role = need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    let mut p = params(&ctx.st, &s, aid, &role);
    p.push(("ids", ids.clone().into()));
    let sql = format!(
        "WITH RECURSIVE {SC_ALBUM}, {SUB} INSERT INTO album_assets (album_id, asset_id, reason, added_by) \
         SELECT %(aid)s, a.id, 'excluded', %(uid)s FROM assets a WHERE a.id = ANY(%(ids)s::uuid[]) AND {} \
         ON CONFLICT (album_id, asset_id) DO NOTHING",
        match_("")
    );
    let n = ids.len();
    crate::tx!(conn, {
        conn.exec("DELETE FROM album_assets WHERE album_id = %s AND asset_id = ANY(%s::uuid[]) AND reason = 'manual'", crate::args![aid, ids.clone()]).await?;
        conn.qn(&sql, p.clone()).await?;
        conn.exec("UPDATE albums SET updated_at = now() WHERE id = %s", crate::args![aid]).await?;
        audit_log(&conn, aid, None, s.user_id, "items.remove", json!({"count": n})).await?;
        Ok(())
    })?;
    ok(json!({"ok": true}))
}

// ---------------------------------------------------------------- 멤버 · 초대

fn account_ok(a: &str) -> bool {
    re!(r"^[a-z0-9._@-]{1,64}$").is_match(a)
}

async fn invite(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let InviteReq { account: raw, role } = parse_body(&body)?;
    write_check(&ctx)?;
    let account = raw.trim().to_lowercase();
    if !(role == "editor" || role == "viewer") || !account_ok(&account) {
        return Err(ApiError::new(400, "invalid"));
    }
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    if account == s.account.to_lowercase() {
        return Err(ApiError::new(400, "invalid"));
    }
    let n = conn
        .q1(
            "SELECT (SELECT count(*) FROM album_members WHERE album_id = %s) + (SELECT count(*) FROM album_invitations WHERE album_id = %s AND status = 'pending')",
            crate::args![aid, aid],
        )
        .await?
        .map(|r| r.i64(0))
        .unwrap_or(0);
    if n >= MAX_MEMBERS {
        return Err(ApiError::new(409, "too many members"));
    }
    crate::tx!(conn, {
        // 계정이 있는지 알려 주지 않는다 (없는 계정에도 같은 응답). 이미 멤버면 아무것도 하지 않는다.
        let exists = conn
            .q1("SELECT 1 FROM album_members m JOIN users u ON u.id = m.user_id WHERE m.album_id = %s AND u.dsm_account = %s", crate::args![aid, account.clone()])
            .await?
            .is_some();
        if !exists {
            // 0.70.1: 이 갤러리에 로그인한 적 있는 계정만 바로 멤버로 추가한다 (이름만 맞는 낯선 사람이 들어오지 못하게). 없는 계정은 거절한다
            let known = conn.q1("SELECT id FROM users WHERE dsm_account = %s", crate::args![account.clone()]).await?;
            let Some(u) = known else { return Err(anyhow::Error::new(ApiErrorWrap(ApiError::new(404, "unknown account")))) };
            conn.exec(
                "INSERT INTO album_members (album_id, user_id, role, added_by) VALUES (%s, %s, %s, %s) ON CONFLICT (album_id, user_id) DO NOTHING",
                crate::args![aid, u.i64(0), role.clone(), s.user_id],
            )
            .await?;
            audit_log(&conn, aid, None, s.user_id, "member.add", json!({"account": account, "role": role})).await?;
        }
        Ok(())
    })?;
    ok_status(201, json!({"ok": true}))
}

/// 초대할 수 있는 계정 목록: 로그인한 적 있고, 아직 멤버도 초대 대기도 아닌 계정 (앨범 소유자만).
async fn invite_candidates(Path(aid): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    let rows = conn
        .q(
            "SELECT u.dsm_account FROM users u WHERE u.id <> %s \
             AND NOT EXISTS (SELECT 1 FROM album_members m WHERE m.album_id = %s AND m.user_id = u.id) \
             AND NOT EXISTS (SELECT 1 FROM album_invitations i WHERE i.album_id = %s AND i.invitee_account = u.dsm_account AND i.status = 'pending') \
             ORDER BY u.dsm_account LIMIT 200",
            crate::args![s.user_id, aid, aid],
        )
        .await?;
    ok(json!({"accounts": rows.iter().map(|r| r.s(0)).collect::<Vec<_>>()}))
}

/// 초대 전에 알려 준다: 이 갤러리에 로그인한 적 있는 계정인지 (앨범 소유자만).
async fn lookup_account(Path(aid): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let Some(account) = ctx.q("account") else { return Err(ApiError::unprocessable("account: field required")) };
    if account.chars().count() > 64 {
        return Err(ApiError::unprocessable("account: too long"));
    }
    let account = account.trim().to_lowercase();
    if !account_ok(&account) {
        return Err(ApiError::new(400, "invalid"));
    }
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    if account == s.account.to_lowercase() {
        return ok(json!({"state": "self"}));
    }
    let u = conn.q1("SELECT id FROM users WHERE dsm_account = %s", crate::args![account.clone()]).await?;
    let member = match &u {
        Some(u) => conn.q1("SELECT 1 FROM album_members WHERE album_id = %s AND user_id = %s", crate::args![aid, u.i64(0)]).await?.is_some(),
        None => false,
    };
    let pending = conn
        .q1("SELECT 1 FROM album_invitations WHERE album_id = %s AND invitee_account = %s AND status = 'pending'", crate::args![aid, account])
        .await?
        .is_some();
    let state = if member {
        "member"
    } else if pending {
        "pending"
    } else if u.is_some() {
        "known"
    } else {
        "unknown"
    };
    ok(json!({"state": state}))
}

async fn revoke_invitation(Path((aid, iid)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let iid = id_of(&iid)?;
    write_check(&ctx)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner"]).await?;
    conn.exec(
        "UPDATE album_invitations SET status = 'revoked', resolved_at = now() WHERE id = %s AND album_id = %s AND status = 'pending'",
        crate::args![iid, aid],
    )
    .await?;
    audit_log(&conn, aid, None, s.user_id, "member.invite_revoke", json!({})).await?;
    no_content_ns()
}

/// 받은 초대를 수락·거절. 로그인한 계정이 초대받은 계정과 같을 때만 된다.
async fn answer_invitation(Path((iid, action)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let iid = id_of(&iid)?;
    write_check(&ctx)?;
    if action != "accept" && action != "decline" {
        return Err(nf());
    }
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let r = crate::tx!(conn, {
        let r = conn
            .q1(
                "SELECT album_id, role FROM album_invitations WHERE id = %s AND invitee_account = %s AND status = 'pending' FOR UPDATE",
                crate::args![iid, s.account.to_lowercase()],
            )
            .await?;
        let Some(r) = r else { return Err(anyhow::Error::new(ApiErrorWrap(nf()))) };
        let album = r.i64(0);
        conn.exec(
            "UPDATE album_invitations SET status = %s, resolved_at = now() WHERE id = %s",
            crate::args![if action == "accept" { "accepted" } else { "declined" }, iid],
        )
        .await?;
        if action == "accept" {
            conn.exec(
                "INSERT INTO album_members (album_id, user_id, role, added_by) SELECT %s, %s, %s, invited_by FROM album_invitations WHERE id = %s \
                 ON CONFLICT (album_id, user_id) DO NOTHING",
                crate::args![album, s.user_id, r.s(1), iid],
            )
            .await?;
        }
        audit_log(&conn, album, None, s.user_id, &format!("member.{action}"), json!({})).await?;
        Ok(album)
    })?;
    ok(json!({"ok": true, "album_id": r}))
}

async fn set_role(Path((aid, uid)): Path<(String, String)>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let uid = id_of(&uid)?;
    let RoleReq { role } = parse_body(&body)?;
    write_check(&ctx)?;
    if role != "editor" && role != "viewer" {
        return Err(ApiError::new(400, "invalid"));
    }
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner"]).await?;
    crate::tx!(conn, {
        let n = conn
            .exec("UPDATE album_members SET role = %s WHERE album_id = %s AND user_id = %s AND role <> 'owner'", crate::args![role.clone(), aid, uid])
            .await?;
        if n == 0 {
            return Err(anyhow::Error::new(ApiErrorWrap(nf())));
        }
        audit_log(&conn, aid, None, s.user_id, "member.role", json!({"target": uid, "role": role})).await?;
        Ok(())
    })?;
    ok(json!({"ok": true}))
}

/// 주인이 멤버를 내보내거나, 멤버가 스스로 나간다. 주인은 나갈 수 없다 (앨범 삭제만 가능).
async fn remove_member(Path((aid, who)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    write_check(&ctx)?;
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let role = need(&conn, aid, s.user_id, &[]).await?;
    let uid = if who == "me" {
        s.user_id
    } else if !who.is_empty() && who.chars().all(|c| c.is_ascii_digit()) {
        who.parse::<i64>().map_err(|_| nf())?
    } else {
        return Err(nf());
    };
    if uid != s.user_id && role != "owner" {
        return Err(ApiError::new(403, "forbidden"));
    }
    crate::tx!(conn, {
        let n = conn.exec("DELETE FROM album_members WHERE album_id = %s AND user_id = %s AND role <> 'owner'", crate::args![aid, uid]).await?;
        if n == 0 {
            return Err(anyhow::Error::new(ApiErrorWrap(nf())));
        }
        let action = if uid != s.user_id { "member.remove" } else { "member.leave" };
        audit_log(&conn, aid, None, s.user_id, action, json!({"target": uid})).await?;
        Ok(())
    })?;
    no_content_ns()
}

// ---------------------------------------------------------------- 공유 범위(조건): 만들기 → 미리보기 → 승인 → 철회

async fn folder_label(conn: &Db, fid: i64) -> ApiResult<String> {
    let r = conn.q1("SELECT source_key, relative_path FROM folders WHERE id = %s", crate::args![fid]).await?;
    Ok(match r {
        None => String::new(),
        Some(r) => {
            let rel = r.s(1);
            if rel.is_empty() {
                r.s(0)
            } else {
                rel.rsplit('/').next().unwrap_or("").to_string()
            }
        }
    })
}

async fn create_scope(Path(aid): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let ScopeReq { folder_id, include_subfolders, media_types, date_from, date_to, allow_motion, share_gps, camera, tag } = parse_body(&body)?;
    let folder_id = folder_id.ok_or_else(|| ApiError::unprocessable("folder_id: field required"))?;
    if folder_id < 1 {
        return Err(ApiError::unprocessable("folder_id: out of range"));
    }
    let include = include_subfolders.unwrap_or(false);
    let types_in: Vec<String> = media_types.unwrap_or_else(|| vec!["image".into(), "video".into()]);
    let allow_motion = allow_motion.unwrap_or(false);
    let share_gps = share_gps.unwrap_or(false);
    write_check(&ctx)?;
    let mut types: Vec<String> = types_in.into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    types.sort();
    if types.iter().any(|t| t != "image" && t != "video") {
        return Err(ApiError::new(400, "invalid media type"));
    }
    if let (Some(f), Some(t)) = (date_from, date_to) {
        if t <= f {
            return Err(ApiError::new(400, "invalid range"));
        }
    }
    let s = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
        let n = conn.q1("SELECT count(*) FROM album_scopes WHERE album_id = %s AND status <> 'revoked'", crate::args![aid]).await?.map(|r| r.i64(0)).unwrap_or(0);
        if n >= MAX_SCOPES {
            return Err(ApiError::new(409, "too many scopes"));
        }
        if conn.q1("SELECT 1 FROM folders WHERE id = %s AND missing_at IS NULL", crate::args![folder_id]).await?.is_none() {
            return Err(nf());
        }
        s
    };
    let camera = camera.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    // 태그는 만드는 사람 자신의 것만 쓸 수 있다
    let tag_id = match tag.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        Some(name) => {
            let conn = ctx.db().await?;
            let r = conn.q1("SELECT id FROM tags WHERE user_id = %s AND lower(name) = lower(%s)", crate::args![s.user_id, name]).await?;
            Some(r.map(|r| r.i64(0)).ok_or_else(|| ApiError::new(400, "unknown tag"))?)
        }
        None => None,
    };
    // 올리는 사람이 그 폴더를 볼 수 없으면 만들 수 없다 (존재 여부도 알리지 않는다)
    if !can_see_folder(&ctx, &s, folder_id).await? {
        return Err(nf());
    }
    let mut conn = ctx.db().await?;
    let sid = crate::tx!(conn, {
        let sid = conn
            .q1(
                "INSERT INTO album_scopes (album_id, folder_id, include_subfolders, media_types, date_from, date_to, allow_motion, share_gps, created_by, camera, tag_id) \
                 VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s) RETURNING id",
                crate::args![aid, folder_id, include, types.clone(), date_from, date_to, allow_motion, share_gps, s.user_id, camera.clone(), tag_id],
            )
            .await?
            .map(|r| r.i64(0))
            .unwrap_or(0);
        audit_log(
            &conn,
            aid,
            None,
            s.user_id,
            "scope.create",
            json!({"scope": sid, "include_subfolders": include, "types": types, "motion": allow_motion, "gps": share_gps}),
        )
        .await?;
        Ok(sid)
    })?;
    ok_status(201, json!({"id": sid, "status": "pending"}))
}

/// 미리보기는 '승인하는 사람'(주인)의 DSM 권한 기준이다 — 올릴 수 있는 것만 센다.
async fn preview(st: &AppState, s: &AppSession, aid: i64, sid: i64) -> ApiResult<J> {
    let stale = st.settings.authz_list_max_stale_seconds;
    let (r, label, unk) = {
        let conn = db::get(&st.pool).await?;
        let Some(r) = conn
            .q1(
                "SELECT folder_id, include_subfolders, media_types, date_from, date_to, allow_motion, share_gps, status, camera, tag_id, \
                 (SELECT t.name FROM tags t WHERE t.id = tag_id) FROM album_scopes WHERE id = %s AND album_id = %s",
                crate::args![sid, aid],
            )
            .await?
        else {
            return Err(nf());
        };
        let label = folder_label(&conn, r.i64(0)).await?;
        let unk: Vec<i64> = conn
            .qn(
                "WITH RECURSIVE sc AS (SELECT 0::bigint AS id, %(pf)s::bigint AS folder_id, %(pinc)s::boolean AS include_subfolders), \
                 sub(scope_id, id) AS (SELECT id, folder_id FROM sc UNION ALL SELECT s.scope_id, f.id FROM sub s JOIN sc ON sc.id = s.scope_id AND sc.include_subfolders \
                 JOIN folders f ON f.parent_id = s.id AND f.missing_at IS NULL) \
                 SELECT DISTINCT f.id FROM sub JOIN folders f ON f.id = sub.id WHERE NOT EXISTS (SELECT 1 FROM user_folder_access u WHERE u.folder_id = f.id AND u.user_id = %(uid)s \
                 AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)) LIMIT %(cap)s",
                vec![
                    ("pf", r.i64(0).into()),
                    ("pinc", r.bool(1).into()),
                    ("uid", s.user_id.into()),
                    ("stale", stale.into()),
                    ("cap", (fv::RESOLVE_CAP as i64).into()),
                ],
            )
            .await?
            .iter()
            .map(|x| x.i64(0))
            .collect();
        (r, label, unk)
    };
    let mut complete = true;
    if !unk.is_empty() {
        complete = fv::resolve_many(st, s, &unk).await.values().all(|v| v.is_some());
    }
    let ptypes: Vec<String> = r.strs(2);
    let p: Vec<(&str, Arg)> = vec![
        ("pf", r.i64(0).into()),
        ("pinc", r.bool(1).into()),
        ("ptypes", ptypes.into()),
        ("pdf", r.ots(3).into()),
        ("pdt", r.ots(4).into()),
        ("pmo", r.bool(5).into()),
        ("pgps", r.bool(6).into()),
        ("pcam", r.os(8).into()),
        ("ptag", r.oi64(9).into()),
        ("uid", s.user_id.into()),
        ("stale", stale.into()),
    ];
    let c = {
        let conn = db::get(&st.pool).await?;
        conn.qn1(&preview_sql(), p).await?.ok_or_else(nf)?
    };
    let (images, videos) = (c.i64(0), c.i64(1));
    Ok(json!({
        "scope_id": sid, "status": r.s(7), "folder": label, "images": images, "videos": videos, "total": images + videos,
        "with_gps": c.i64(2), "motion": c.i64(3), "from": iso_z_opt(c.ots(4)), "to": iso_z_opt(c.ots(5)), "folders": c.i64(6),
        "complete": complete, "camera": r.os(8), "tag": r.os(10), "include_subfolders": r.bool(1), "allow_motion": r.bool(5), "share_gps": r.bool(6),
    }))
}

async fn scope_preview(Path((aid, sid)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let sid = id_of(&sid)?;
    let s = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
        s
    };
    ok(preview(&ctx.st, &s, aid, sid).await?)
}

/// 주인만 승인한다. 승인 직전에 같은 미리보기를 다시 계산해 사용자가 본 숫자와 다르면 적용하지 않고 새 숫자를 돌려준다.
async fn approve_scope(Path((aid, sid)): Path<(String, String)>, ctx: Ctx, body: Bytes) -> ApiResult {
    let aid = id_of(&aid)?;
    let sid = id_of(&sid)?;
    let ApproveReq { expected_total } = parse_body(&body)?;
    let expected = expected_total.ok_or_else(|| ApiError::unprocessable("expected_total: field required"))?;
    if expected < 0 {
        return Err(ApiError::unprocessable("expected_total: out of range"));
    }
    write_check(&ctx)?;
    let s = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        need(&conn, aid, s.user_id, &["owner"]).await?;
        s
    };
    let pv = preview(&ctx.st, &s, aid, sid).await?;
    if pv["status"] != "pending" {
        return Err(ApiError::new(409, "not pending"));
    }
    if pv["complete"] != J::Bool(true) {
        return Err(ApiError::new(409, "permissions still being checked"));
    }
    let total = pv["total"].as_i64().unwrap_or(0);
    if total != expected {
        return ok_status(409, json!({"changed": true, "preview": pv}));
    }
    let mut conn = ctx.db().await?;
    crate::tx!(conn, {
        let n = conn
            .exec(
                "UPDATE album_scopes SET status = 'approved', approved_by = %s, approved_at = now(), approved_count = %s WHERE id = %s AND album_id = %s AND status = 'pending'",
                crate::args![s.user_id, total, sid, aid],
            )
            .await?;
        if n == 0 {
            return Err(anyhow::Error::new(ApiErrorWrap(ApiError::new(409, "not pending"))));
        }
        conn.exec("UPDATE albums SET updated_at = now() WHERE id = %s", crate::args![aid]).await?;
        audit_log(&conn, aid, None, s.user_id, "scope.approve", json!({"scope": sid, "total": total, "gps": pv["share_gps"], "motion": pv["allow_motion"]})).await?;
        Ok(())
    })?;
    ok(json!({"ok": true, "total": total}))
}

/// 철회(주인) 또는 대기 중인 조건 취소(만든 편집자).
async fn revoke_scope(Path((aid, sid)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let sid = id_of(&sid)?;
    write_check(&ctx)?;
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let role = need(&conn, aid, s.user_id, &["owner", "editor"]).await?;
    crate::tx!(conn, {
        let r = conn.q1("SELECT status, created_by FROM album_scopes WHERE id = %s AND album_id = %s FOR UPDATE", crate::args![sid, aid]).await?;
        let Some(r) = r else { return Err(anyhow::Error::new(ApiErrorWrap(nf()))) };
        if role != "owner" && !(r.s(0) == "pending" && r.oi64(1) == Some(s.user_id)) {
            return Err(anyhow::Error::new(ApiErrorWrap(ApiError::new(403, "forbidden"))));
        }
        conn.exec("UPDATE album_scopes SET status = 'revoked', revoked_at = now() WHERE id = %s", crate::args![sid]).await?;
        conn.exec("UPDATE albums SET updated_at = now() WHERE id = %s", crate::args![aid]).await?;
        audit_log(&conn, aid, None, s.user_id, "scope.revoke", json!({"scope": sid, "was": r.s(0)})).await?;
        Ok(())
    })?;
    ok(json!({"ok": true}))
}

