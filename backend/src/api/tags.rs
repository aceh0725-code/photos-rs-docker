//! 태그 (예전 api/tags.py). 태그는 사용자별이고 원본 파일은 건드리지 않는다.
use std::collections::{HashMap, HashSet};

use axum::extract::Path;
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Value as J};
use unicode_general_category::{get_general_category, GeneralCategory as GC};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use super::favorites::{page_args, uid_of, vscope};
use super::timeline::{self as tl, decode_cursor, encode_cursor};
use crate::db::{Arg, Db, RowExt};
use crate::sessions::AppSession;
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
const MAX_PER_ASSET: usize = 20;
const MAX_BULK: usize = 20000;
const NAME_MAX: usize = 30;

const ACCESS: &str = "JOIN asset_vis v ON v.asset_id = at.asset_id \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = t.user_id AND u.allowed \
AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)";

pub fn routes() -> Router {
    Router::new()
        .route("/api/tags", get(listing_tags).delete(delete_tag))
        .route("/api/tags/asset/{asset_id}", get(get_asset_tags).put(put_asset_tags))
        .route("/api/tags/bulk", post(bulk))
        .route("/api/tags/rename", post(rename))
        .route("/api/tags/items", get(items))
}

fn is_other(c: char) -> bool {
    matches!(get_general_category(c), GC::Control | GC::Format | GC::Surrogate | GC::PrivateUse | GC::Unassigned)
}

/// 태그 이름 하나를 정리한다 (앞뒤 공백·앞의 #·연속 공백). 쓸 수 없으면 None.
pub fn clean(name: Option<&J>) -> Option<String> {
    let s = name?.as_str()?;
    let n: String = s.nfc().collect();
    let n = n.trim().trim_start_matches('#').trim();
    let s = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() || s.chars().count() > NAME_MAX || s.chars().any(is_other) {
        return None;
    }
    Some(s)
}

pub fn clean_many(names: Option<&J>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Some(J::Array(a)) = names {
        for n in a {
            if let Some(c) = clean(Some(n)) {
                if seen.insert(c.to_lowercase()) {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// 읽을 수 있는 사진 id 만 돌려준다
async fn can_read(ctx: &Ctx, s: &AppSession, ids: &[Uuid]) -> ApiResult<Vec<Uuid>> {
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

async fn tags_of(conn: &Db, uid: i64, aid: Uuid) -> ApiResult<Vec<String>> {
    Ok(conn
        .q(
            "SELECT t.name FROM asset_tags at JOIN tags t ON t.id = at.tag_id WHERE t.user_id = %s AND at.asset_id = %s ORDER BY at.created_at, t.name",
            crate::args![uid, aid],
        )
        .await?
        .iter()
        .map(|r| r.s(0))
        .collect())
}

async fn drop_unused(conn: &Db, uid: i64) -> Result<(), crate::db::DbError> {
    conn.exec("DELETE FROM tags t WHERE t.user_id = %s AND NOT EXISTS (SELECT 1 FROM asset_tags at WHERE at.tag_id = t.id)", crate::args![uid]).await?;
    Ok(())
}

async fn ensure(conn: &Db, uid: i64, names: &[String]) -> Result<Vec<i64>, crate::db::DbError> {
    let mut out: Vec<(String, i64)> = Vec::new();
    for n in names {
        let r = conn
            .q1(
                "INSERT INTO tags (user_id, name) VALUES (%s, %s) ON CONFLICT (user_id, lower(name)) DO UPDATE SET name = tags.name RETURNING id",
                crate::args![uid, n.clone()],
            )
            .await?;
        let id = r.map(|r| r.i64(0)).unwrap_or(0);
        let k = n.to_lowercase();
        if let Some(e) = out.iter_mut().find(|e| e.0 == k) {
            e.1 = id;
        } else {
            out.push((k, id));
        }
    }
    Ok(out.into_iter().map(|e| e.1).collect())
}

async fn listing_tags(ctx: Ctx) -> ApiResult {
    let skeys = ctx.scope_keys();
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let rows = conn
        .q(
            "SELECT t.name, count(u.folder_id) FROM tags t LEFT JOIN asset_tags at ON at.tag_id = t.id \
             LEFT JOIN asset_vis v ON v.asset_id = at.asset_id AND (%s::text[] IS NULL OR v.source_key = ANY(%s)) \
             LEFT JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = t.user_id AND u.allowed AND u.checked_at > now() - make_interval(secs => %s::float8) \
             WHERE t.user_id = %s GROUP BY t.id, t.name HAVING count(at.asset_id) > 0 AND (%s::text[] IS NULL OR count(u.folder_id) > 0) ORDER BY count(u.folder_id) DESC, t.name",
            crate::args![skeys.clone(), skeys.clone(), ctx.st.settings.authz_list_max_stale_seconds, s.user_id, skeys],
        )
        .await?;
    let tags: Vec<J> = rows.iter().map(|r| json!({"name": r.s(0), "count": r.i64(1)})).collect();
    Ok(json_with(&json!({"tags": tags}), &NO_STORE))
}

async fn get_asset_tags(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = uid_of(&asset_id)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if can_read(&ctx, &s, &[aid]).await?.is_empty() {
        return Err(ApiError::not_found());
    }
    let conn = ctx.db().await?;
    Ok(json_with(&json!({"tags": tags_of(&conn, s.user_id, aid).await?}), &NO_STORE))
}

/// 사진의 태그를 통째로 바꾼다: {"tags": ["여행", "가족"]}
async fn put_asset_tags(Path(asset_id): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    super::albums::reset_cache();
    let body = parse_json_body(&body)?;
    let aid = uid_of(&asset_id)?;
    let names = clean_many(body.as_object().and_then(|o| o.get("tags")));
    if names.len() > MAX_PER_ASSET {
        return Err(ApiError::new(422, "too many tags"));
    }
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if can_read(&ctx, &s, &[aid]).await?.is_empty() {
        return Err(ApiError::not_found());
    }
    let mut conn = ctx.db().await?;
    crate::tx!(conn, {
        let ids = ensure(&conn, s.user_id, &names).await?;
        conn.exec(
            "DELETE FROM asset_tags at USING tags t WHERE at.tag_id = t.id AND t.user_id = %s AND at.asset_id = %s AND NOT (t.id = ANY(%s))",
            crate::args![s.user_id, aid, ids.clone()],
        )
        .await?;
        for tid in &ids {
            conn.exec("INSERT INTO asset_tags (tag_id, asset_id) VALUES (%s, %s) ON CONFLICT DO NOTHING", crate::args![*tid, aid]).await?;
        }
        drop_unused(&conn, s.user_id).await?;
        Ok(())
    })?;
    Ok(json_with(&json!({"tags": tags_of(&conn, s.user_id, aid).await?}), &NO_STORE))
}

fn py_str(v: &J) -> String {
    match v {
        J::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// 여러 장에 태그를 더하거나 뺀다: {"asset_ids": [...], "add": [...], "remove": [...]}
async fn bulk(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    super::albums::reset_cache();
    let body = parse_json_body(&body)?;
    let empty = serde_json::Map::new();
    let o = body.as_object().unwrap_or(&empty);
    let mut ids: Vec<Uuid> = Vec::new();
    let mut seen = HashSet::new();
    if let Some(J::Array(a)) = o.get("asset_ids") {
        for x in a {
            if let Some(u) = parse_uuid_lenient(&py_str(x)) {
                if seen.insert(u) {
                    ids.push(u);
                }
            }
        }
    }
    ids.truncate(MAX_BULK);
    let add = clean_many(o.get("add"));
    let rem = clean_many(o.get("remove"));
    if ids.is_empty() || (add.is_empty() && rem.is_empty()) {
        return Err(ApiError::new(422, "nothing to do"));
    }
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let okids = can_read(&ctx, &s, &ids).await?;
    let mut conn = ctx.db().await?;
    crate::tx!(conn, {
        if !add.is_empty() && !okids.is_empty() {
            let t = ensure(&conn, s.user_id, &add).await?;
            conn.exec(
                "INSERT INTO asset_tags (tag_id, asset_id) SELECT t, a FROM unnest(%s::bigint[]) t CROSS JOIN unnest(%s::uuid[]) a ON CONFLICT DO NOTHING",
                crate::args![t, okids.clone()],
            )
            .await?;
        }
        if !rem.is_empty() && !okids.is_empty() {
            let lows: Vec<String> = rem.iter().map(|n| n.to_lowercase()).collect();
            conn.exec(
                "DELETE FROM asset_tags at USING tags t WHERE at.tag_id = t.id AND t.user_id = %s AND lower(t.name) = ANY(%s) AND at.asset_id = ANY(%s::uuid[])",
                crate::args![s.user_id, lows, okids.clone()],
            )
            .await?;
        }
        drop_unused(&conn, s.user_id).await?;
        Ok(())
    })?;
    Ok(json_with(&json!({"changed": okids.len(), "skipped": ids.len() - okids.len()}), &NO_STORE))
}

/// 태그 이름 바꾸기: {"from": "여행", "to": "여행 2025"}. 이미 있는 이름이면 합친다.
async fn rename(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    super::albums::reset_cache();
    let body = parse_json_body(&body)?;
    let o = body.as_object();
    let a = clean(o.and_then(|o| o.get("from")));
    let b = clean(o.and_then(|o| o.get("to")));
    let (Some(a), Some(b)) = (a, b) else { return Err(ApiError::new(422, "bad name")) };
    let mut conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    crate::tx!(conn, {
        let src = conn.q1("SELECT id FROM tags WHERE user_id = %s AND lower(name) = lower(%s)", crate::args![s.user_id, a.clone()]).await?;
        let Some(src) = src else { return Err(anyhow::Error::new(ApiErrorWrap(ApiError::not_found()))) };
        let src = src.i64(0);
        let dst = conn.q1("SELECT id FROM tags WHERE user_id = %s AND lower(name) = lower(%s)", crate::args![s.user_id, b.clone()]).await?.map(|r| r.i64(0));
        match dst {
            Some(d) if d != src => {
                conn.exec("INSERT INTO asset_tags (tag_id, asset_id) SELECT %s, asset_id FROM asset_tags WHERE tag_id = %s ON CONFLICT DO NOTHING", crate::args![d, src]).await?;
                conn.exec("DELETE FROM tags WHERE id = %s", crate::args![src]).await?;
            }
            _ => {
                conn.exec("UPDATE tags SET name = %s WHERE id = %s", crate::args![b.clone(), src]).await?;
            }
        }
        Ok(())
    })?;
    Ok(json_with(&json!({"ok": true, "name": b}), &NO_STORE))
}

fn name_q(ctx: &Ctx) -> ApiResult<String> {
    let Some(name) = ctx.q("name") else { return Err(ApiError::unprocessable("name: field required")) };
    if name.chars().count() > 100 {
        return Err(ApiError::unprocessable("name: too long"));
    }
    Ok(name)
}

async fn delete_tag(ctx: Ctx) -> ApiResult {
    let name = name_q(&ctx)?;
    ctx.check_origin()?;
    ctx.check_csrf()?;
    super::albums::reset_cache();
    let Some(n) = clean(Some(&J::String(name))) else { return Err(ApiError::new(422, "bad name")) };
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    conn.exec("DELETE FROM tags WHERE user_id = %s AND lower(name) = lower(%s)", crate::args![s.user_id, n]).await?;
    Ok(json_with(&json!({"ok": true}), &NO_STORE))
}

/// 이 태그가 붙은 사진 (최신순). 즐겨찾기 목록과 같은 모양이다.
async fn items(ctx: Ctx) -> ApiResult {
    let name = name_q(&ctx)?;
    let (cursor, limit) = page_args(&ctx)?;
    let Some(n) = clean(Some(&J::String(name))) else { return Err(ApiError::new(422, "bad name")) };
    let after = match &cursor {
        Some(c) => Some(decode_cursor(c)?),
        None => None,
    };
    let st = &ctx.st;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut p: Vec<(&str, Arg)> = vec![
        ("uid", s.user_id.into()),
        ("name", n.into()),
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
    let sql = format!(
        "SELECT v.asset_id, v.t FROM tags t JOIN asset_tags at ON at.tag_id = t.id {ACCESS} \
         WHERE t.user_id = %(uid)s AND lower(t.name) = lower(%(name)s) {} {clause} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(n)s",
        vscope()
    );
    let order: Vec<Uuid> = conn.qn(&sql, p.clone()).await?.iter().map(|r| r.uuid(0)).collect();
    let rows = tl::rows_for(&conn, &order).await?;
    let total = if after.is_none() {
        let sql = format!(
            "SELECT count(*) FROM tags t JOIN asset_tags at ON at.tag_id = t.id {ACCESS} WHERE t.user_id = %(uid)s AND lower(t.name) = lower(%(name)s) {}",
            vscope()
        );
        conn.qn1(&sql, p).await?.map(|r| J::from(r.i64(0))).unwrap_or(J::Null)
    } else {
        J::Null
    };
    let more = rows.len() as i64 > limit;
    let page = &rows[..rows.len().min(limit as usize)];
    let next = if more { page.last().map(|r| J::String(encode_cursor(&r.t, &r.id))).unwrap_or(J::Null) } else { J::Null };
    let out: Vec<J> = page.iter().map(tl::item_json).collect();
    Ok(json_with(&json!({"items": out, "next_cursor": next, "total": total, "timezone": st.settings.app_timezone}), &NO_STORE))
}
