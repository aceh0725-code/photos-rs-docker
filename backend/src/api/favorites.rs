//! 즐겨찾기 · 최근 추가 (예전 api/favorites.py). 원본 파일은 건드리지 않는다.
//! 보는 권한은 새로 만들지 않는다: 켤 때와 목록을 만들 때 모두 기존 폴더 권한을 쓴다.
use std::collections::HashMap;

use axum::extract::Path;
use axum::routing::{get, put};
use axum::Router;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::timeline::{self as tl, decode_cursor, encode_cursor};
use crate::db::{Arg, RowExt};
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
const MAX_IDS: i64 = 20000;

const LIST_SQL: &str = "SELECT v.asset_id, v.t FROM favorites f \
JOIN asset_vis v ON v.asset_id = f.asset_id \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = f.user_id AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE f.user_id = %(uid)s {scope} {cursor} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(n)s";

const RECENT_SQL: &str = "SELECT a.id, a.created_at FROM asset_vis v JOIN assets a ON a.id = v.asset_id \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE true {scope} {cursor} ORDER BY a.created_at DESC, a.id DESC LIMIT %(n)s";

const RECENT_MAX: i64 = 300;

pub fn routes() -> Router {
    Router::new()
        .route("/api/favorites", get(listing))
        .route("/api/favorites/ids", get(ids))
        .route("/api/favorites/{asset_id}", put(add).delete(remove))
        .route("/api/recent", get(recent))
}

pub fn vscope() -> String {
    SCOPE_SQL.replace("a.source_key", "v.source_key")
}

pub fn uid_of(v: &str) -> ApiResult<Uuid> {
    parse_uuid_lenient(v).ok_or_else(ApiError::not_found)
}

/// cursor (최대 200자) 와 limit (1~500)
pub fn page_args(ctx: &Ctx) -> ApiResult<(Option<String>, i64)> {
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|c| c.chars().count() > 200).unwrap_or(false) {
        return Err(ApiError::unprocessable("cursor: too long"));
    }
    let limit = ctx.q_int_range("limit", 100, 1, 500)?;
    Ok((cursor.filter(|c| !c.is_empty()), limit))
}

async fn add(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let aid = uid_of(&asset_id)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let row = conn
        .q1("SELECT folder_id FROM assets WHERE id = %s AND status IN ('active', 'processing') AND NOT motion_hidden", crate::args![aid])
        .await?;
    let Some(row) = row else { return Err(ApiError::not_found()) };
    if !ctx.st.authz.can_read_folder(&conn, &s, row.i64(0)).await {
        return Err(ApiError::not_found());
    }
    conn.exec("INSERT INTO favorites (user_id, asset_id) VALUES (%s, %s) ON CONFLICT DO NOTHING", crate::args![s.user_id, aid]).await?;
    Ok(no_content())
}

async fn remove(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let aid = uid_of(&asset_id)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    conn.exec("DELETE FROM favorites WHERE user_id = %s AND asset_id = %s", crate::args![s.user_id, aid]).await?;
    Ok(no_content())
}

/// 하트 표시용: 내 즐겨찾기 중 지금 볼 수 있는 사진의 id
async fn ids(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let rows = conn
        .q(
            "SELECT f.asset_id FROM favorites f JOIN asset_vis v ON v.asset_id = f.asset_id \
             JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = f.user_id AND u.allowed \
             AND u.checked_at > now() - make_interval(secs => %s::float8) \
             WHERE f.user_id = %s ORDER BY f.created_at DESC LIMIT %s",
            crate::args![ctx.st.settings.authz_list_max_stale_seconds, s.user_id, MAX_IDS],
        )
        .await?;
    Ok(json_with(&json!({"ids": rows.iter().map(|r| r.uuid(0).to_string()).collect::<Vec<_>>()}), &NO_STORE))
}

async fn listing(ctx: Ctx) -> ApiResult {
    let (cursor, limit) = page_args(&ctx)?;
    let after = match &cursor {
        Some(c) => Some(decode_cursor(c)?),
        None => None,
    };
    let st = &ctx.st;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut p: Vec<(&str, Arg)> = vec![
        ("uid", s.user_id.into()),
        ("stale", st.settings.authz_list_max_stale_seconds.into()),
        ("n", (limit + 1).into()),
        ("skeys", ctx.scope_keys().into()),
    ];
    let mut clause = "";
    if let Some((t, id)) = after {
        clause = "AND (v.t, v.asset_id) < (%(after_t)s, %(after_id)s)";
        p.push(("after_t", t.into()));
        p.push(("after_id", id.into()));
    }
    let order: Vec<Uuid> = conn.qn(&LIST_SQL.replace("{scope}", &vscope()).replace("{cursor}", clause), p.clone()).await?.iter().map(|r| r.uuid(0)).collect();
    let rows = tl::rows_for(&conn, &order).await?;
    let total = if after.is_none() {
        let sql = format!(
            "SELECT count(*) FROM favorites f JOIN asset_vis v ON v.asset_id = f.asset_id \
             JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = f.user_id AND u.allowed \
             AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) WHERE f.user_id = %(uid)s {}",
            vscope()
        );
        conn.qn1(&sql, p).await?.map(|r| J::from(r.i64(0))).unwrap_or(J::Null)
    } else {
        J::Null
    };
    let more = rows.len() as i64 > limit;
    let page = &rows[..rows.len().min(limit as usize)];
    let next = if more { page.last().map(|r| J::String(encode_cursor(&r.t, &r.id))).unwrap_or(J::Null) } else { J::Null };
    let items: Vec<J> = page.iter().map(tl::item_json).collect();
    Ok(json_with(&json!({"items": items, "next_cursor": next, "total": total, "timezone": st.settings.app_timezone}), &NO_STORE))
}

/// 최근 추가: 이 앱이 사진을 처음 알게 된 시각(assets.created_at) 순
async fn recent(ctx: Ctx) -> ApiResult {
    let (cursor, limit) = page_args(&ctx)?;
    let after = match &cursor {
        Some(c) => Some(decode_cursor(c)?),
        None => None,
    };
    let st = &ctx.st;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut p: Vec<(&str, Arg)> = vec![
        ("uid", s.user_id.into()),
        ("stale", st.settings.authz_list_max_stale_seconds.into()),
        ("n", (limit + 1).into()),
        ("skeys", ctx.scope_keys().into()),
    ];
    // 0.72.0: 최근 추가는 최근 30일, 최대 RECENT_MAX 장까지만 (처음 한꺼번에 들인 사진이 전부 뜨지 않게)
    let mut clause = String::from("AND a.created_at > now() - interval '30 days'");
    {
        let sql = RECENT_SQL.replace("{scope}", &vscope()).replace("{cursor}", &clause).replace("SELECT a.id, a.created_at", "SELECT a.created_at").replace("LIMIT %(n)s", "OFFSET %(maxm1)s LIMIT 1");
        let mut pc = p.clone();
        pc.push(("maxm1", (RECENT_MAX - 1).into()));
        if let Some(r) = conn.qn1(&sql, pc).await? {
            p.push(("cut", r.ts(0).into()));
            clause.push_str(" AND a.created_at >= %(cut)s");
        }
    }
    if let Some((t, id)) = after {
        clause.push_str(" AND (a.created_at, a.id) < (%(after_t)s, %(after_id)s)");
        p.push(("after_t", t.into()));
        p.push(("after_id", id.into()));
    }
    // 0.66.0: 첫 쪽에서는 전체 장수도 알려 준다 (예전엔 null 이라 발견 카드가 "1장"으로 보였다)
    let total = if after.is_none() {
        let sql = format!(
            "SELECT count(*) FROM asset_vis v JOIN assets a ON a.id = v.asset_id \
             JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
             AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) WHERE true {} AND a.created_at > now() - interval '30 days'{}",
            vscope(),
            if p.iter().any(|(k, _)| *k == "cut") { " AND a.created_at >= %(cut)s" } else { "" }
        );
        conn.qn1(&sql, p.clone()).await?.map(|r| J::from(r.i64(0))).unwrap_or(J::Null)
    } else {
        J::Null
    };
    let picked = conn.qn(&RECENT_SQL.replace("{scope}", &vscope()).replace("{cursor}", &clause), p).await?;
    let order: Vec<Uuid> = picked.iter().map(|r| r.uuid(0)).collect();
    let added: HashMap<Uuid, chrono::DateTime<chrono::Utc>> = picked.iter().map(|r| (r.uuid(0), r.ts(1))).collect();
    let rows = tl::rows_for(&conn, &order).await?;
    let more = rows.len() as i64 > limit;
    let page = &rows[..rows.len().min(limit as usize)];
    let next = if more { page.last().map(|r| J::String(encode_cursor(&added[&r.id], &r.id))).unwrap_or(J::Null) } else { J::Null };
    let items: Vec<J> = page.iter().map(tl::item_json).collect();
    Ok(json_with(&json!({"items": items, "next_cursor": next, "total": total, "timezone": st.settings.app_timezone}), &NO_STORE))
}
