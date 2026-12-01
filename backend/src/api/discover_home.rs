//! 0.82.0 발견 탭 홈의 모음: 종류별(동영상·움직이는 사진·360°·RAW), 연도별, 장소.
//! - GET /api/discover/home  : 모음마다 장수와 대표 사진 (한 번에)
//! - GET /api/discover/items : 모음 하나의 사진 목록 (k = video | live | pano | raw | y<연도>), 최근 것부터, cursor 로 이어 받기
//! 장소 사진은 지도 API(/api/map/photos, 영역)로 받는다. DB(색인)만 읽고 파일은 열지 않는다 (NAS 디스크를 깨우지 않는다).
use std::collections::HashMap;

use axum::routing::get;
use axum::Router;
use chrono::TimeZone;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::favorites::{page_args, vscope};
use super::timeline as tl;
use crate::db::{Arg, RowExt};
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
/// 장소를 묶는 칸 크기: 지도 단계 7 (약 0.7°, 도시 하나 남짓)
const PLACE_LEVEL: i32 = 7;
const PLACES_MAX: i64 = 12;

const VIS: &str = "FROM asset_vis v JOIN assets a ON a.id = v.asset_id \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE true {scope}";

/// 종류 (설정 > 저장공간의 종류 분류와 같은 기준. RAW 는 색인되는 DNG 만)
const KINDS: [(&str, &str); 4] = [
    ("video", "a.media_type = 'video'"),
    ("live", "a.motion_status = 'supported' AND (a.motion_source = 'embedded_range' OR a.motion_asset_id IS NOT NULL)"),
    ("pano", "a.media_type = 'image' AND a.width >= 3000 AND a.height > 0 AND a.width::float8 / a.height BETWEEN 1.97 AND 2.03"),
    ("raw", "lower(a.filename) LIKE '%%.dng'"),
];

pub fn routes() -> Router {
    Router::new().route("/api/discover/home", get(home)).route("/api/discover/items", get(items))
}

fn base(ctx: &Ctx, uid: i64) -> Vec<(&'static str, Arg)> {
    vec![("uid", uid.into()), ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()), ("skeys", ctx.scope_keys().into())]
}

fn vis() -> String {
    VIS.replace("{scope}", &vscope())
}

/// 대표 사진들을 타임라인 항목 모양으로
async fn covers(conn: &crate::db::Db, ids: &[Uuid]) -> anyhow::Result<HashMap<Uuid, J>> {
    let rows = tl::rows_for(conn, ids).await?;
    Ok(rows.iter().map(|r| (r.id, tl::item_json(r))).collect())
}

async fn home(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let p = base(&ctx, s.user_id);
    let vis = vis();
    let mut ids: Vec<Uuid> = Vec::new();

    // 종류별: 한 번 훑어 장수를 세고, 있는 종류만 대표 사진(가장 최근)을 따로 고른다
    let cnt_sql = format!(
        "SELECT {} {vis}",
        KINDS.iter().map(|(_, c)| format!("count(*) FILTER (WHERE {c})")).collect::<Vec<_>>().join(", ")
    );
    let cnt = conn.qn1(&cnt_sql, p.clone()).await?;
    let mut kinds: Vec<(&str, i64, Option<Uuid>)> = Vec::new();
    for (i, (k, c)) in KINDS.iter().enumerate() {
        let n = cnt.as_ref().map(|r| r.i64(i)).unwrap_or(0);
        if n == 0 {
            continue;
        }
        let cov = conn.qn1(&format!("SELECT a.id {vis} AND {c} ORDER BY v.t DESC, v.asset_id DESC LIMIT 1"), p.clone()).await?.map(|r| r.uuid(0));
        cov.map(|x| ids.push(x));
        kinds.push((k, n, cov));
    }

    // 연도별: 해마다 장수와 그해 가장 최근 사진
    let mut py = p.clone();
    py.push(("tz", ctx.st.settings.app_timezone.clone().into()));
    let years = conn
        .qn(
            &format!(
                "WITH c AS (SELECT extract(year FROM v.t AT TIME ZONE %(tz)s)::int y, v.asset_id, v.t {vis}), \
                 g AS (SELECT y, count(*) n FROM c GROUP BY y) \
                 SELECT DISTINCT ON (g.y) g.y, g.n, c.asset_id FROM g JOIN c USING (y) ORDER BY g.y DESC, c.t DESC, c.asset_id DESC"
            ),
            py,
        )
        .await?;
    ids.extend(years.iter().map(|r| r.uuid(2)));

    // 장소: 위치가 있는 사진을 칸으로 묶어 많이 찍은 곳부터
    let f = super::map::cell_deg(PLACE_LEVEL);
    let mut pp = p.clone();
    pp.push(("f", f.into()));
    pp.push(("lim", PLACES_MAX.into()));
    let places = conn
        .qn(
            &format!(
                "WITH c AS (SELECT floor(p.lat / %(f)s)::int gy, floor(p.lon / %(f)s)::int gx, p.asset_id, p.t, p.lat, p.lon FROM map_points p \
                 JOIN user_folder_access u ON u.folder_id = p.folder_id AND u.user_id = %(uid)s AND u.allowed \
                      AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) WHERE true {}), \
                 g AS (SELECT gy, gx, count(*) n, avg(lat) la, avg(lon) lo FROM c GROUP BY 1, 2 ORDER BY n DESC, gy, gx LIMIT %(lim)s) \
                 SELECT DISTINCT ON (g.gy, g.gx) g.gy, g.gx, g.n, g.la, g.lo, c.asset_id FROM g JOIN c USING (gy, gx) \
                 ORDER BY g.gy, g.gx, c.t DESC, c.asset_id DESC",
                SCOPE_SQL.replace("a.source_key", "p.source_key")
            ),
            pp,
        )
        .await?;
    ids.extend(places.iter().map(|r| r.uuid(5)));

    let cv = covers(&conn, &ids).await?;
    let cover = |id: Option<Uuid>| id.and_then(|x| cv.get(&x).cloned()).unwrap_or(J::Null);
    let kinds: Vec<J> = kinds.iter().map(|(k, n, c)| json!({"k": k, "n": n, "cover": cover(*c)})).collect();
    let years: Vec<J> = years.iter().map(|r| json!({"y": r.i64(0), "n": r.i64(1), "cover": cover(Some(r.uuid(2)))})).collect();
    let mut places: Vec<(i64, J)> = places
        .iter()
        .map(|r| {
            let (gy, gx) = (r.i64(0) as f64, r.i64(1) as f64);
            (
                r.i64(2),
                json!({"n": r.i64(2), "lat": r.f64(3), "lon": r.f64(4), "south": gy * f, "north": (gy + 1.0) * f, "west": gx * f, "east": (gx + 1.0) * f, "cover": cover(Some(r.uuid(5)))}),
            )
        })
        .collect();
    places.sort_by(|a, b| b.0.cmp(&a.0));
    let places: Vec<J> = places.into_iter().map(|x| x.1).collect();
    Ok(json_with(&json!({"kinds": kinds, "years": years, "places": places}), &NO_STORE))
}

async fn items(ctx: Ctx) -> ApiResult {
    let k = ctx.q("k").unwrap_or_default();
    let (cursor, limit) = page_args(&ctx)?;
    let after = match &cursor {
        Some(c) => Some(tl::decode_cursor(c)?),
        None => None,
    };
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut p = base(&ctx, s.user_id);
    let cond = if let Some((_, c)) = KINDS.iter().find(|(n, _)| *n == k) {
        c.to_string()
    } else if let Some(y) = k.strip_prefix('y').and_then(|y| y.parse::<i32>().ok()).filter(|y| (1800..=3000).contains(y)) {
        let tz = ctx.st.settings.tz();
        let (Some(y0), Some(y1)) = (tz.with_ymd_and_hms(y, 1, 1, 0, 0, 0).earliest(), tz.with_ymd_and_hms(y + 1, 1, 1, 0, 0, 0).earliest()) else {
            return Err(ApiError::unprocessable("k: bad year"));
        };
        p.push(("y0", y0.with_timezone(&chrono::Utc).into()));
        p.push(("y1", y1.with_timezone(&chrono::Utc).into()));
        "v.t >= %(y0)s AND v.t < %(y1)s".to_string()
    } else {
        return Err(ApiError::unprocessable("k: video | live | pano | raw | y<year>"));
    };
    let vis = vis();
    let total = if after.is_none() { conn.qn1(&format!("SELECT count(*) {vis} AND {cond}"), p.clone()).await?.map(|r| J::from(r.i64(0))).unwrap_or(J::Null) } else { J::Null };
    let mut clause = String::new();
    if let Some((t, id)) = after {
        clause.push_str(" AND (v.t, v.asset_id) < (%(after_t)s, %(after_id)s)");
        p.push(("after_t", t.into()));
        p.push(("after_id", id.into()));
    }
    p.push(("n", (limit + 1).into()));
    let picked = conn.qn(&format!("SELECT v.asset_id, v.t {vis} AND {cond}{clause} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(n)s"), p).await?;
    let order: Vec<Uuid> = picked.iter().map(|r| r.uuid(0)).collect();
    let at: HashMap<Uuid, chrono::DateTime<chrono::Utc>> = picked.iter().map(|r| (r.uuid(0), r.ts(1))).collect();
    let rows = tl::rows_for(&conn, &order).await?;
    let more = rows.len() as i64 > limit;
    let page = &rows[..rows.len().min(limit as usize)];
    let next = if more { page.last().map(|r| J::String(tl::encode_cursor(&at[&r.id], &r.id))).unwrap_or(J::Null) } else { J::Null };
    let items: Vec<J> = page.iter().map(tl::item_json).collect();
    Ok(json_with(&json!({"items": items, "next_cursor": next, "total": total, "timezone": ctx.st.settings.app_timezone}), &NO_STORE))
}
