//! 타임라인 목록 (예전 api/timeline.py). 메타데이터만 돌려주며 이미지는 /api/assets/{id}/thumbnail 로 따로 받는다.
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::routing::get;
use axum::Router;
use chrono::{DateTime, TimeZone, Utc};
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::util::TtlCache;
use crate::authz::RefreshErr;
use crate::db::{Arg, Db, RowExt};
use crate::derivatives as dv;
use crate::jobs::{self, Enq, INTERACTIVE_PRIORITY};
use crate::web::*;

pub const PLACEHOLDER_FIRST: usize = 48;

pub fn routes() -> Router {
    Router::new()
        .route("/api/timeline", get(timeline))
        .route("/api/timeline/head", get(timeline_head))
        .route("/api/timeline/placeholders", get(placeholders))
}

/// 한 번에 물을 수 있는 사진 수
const PH_MAX_IDS: usize = 1000;

/// 이 사진들의 흐린 자리표시 (GET /api/timeline/placeholders?ids=a,b,c). 미리 받아 둔 가벼운 목록(lite=1)에는 자리표시가 없어서,
/// 멀리 뛴 자리를 그릴 때 화면에 꺼낸 사진 것만 묻는다. DB 에 있는 것만 주고 만들지 않는다 (디스크를 읽지 않는다).
/// 볼 수 있는 폴더(타임라인과 같은 조건)의 사진만 담는다.
async fn placeholders(ctx: Ctx) -> ApiResult {
    let mut ids: Vec<Uuid> = Vec::new();
    for p in ctx.q("ids").unwrap_or_default().split(',') {
        if let Ok(u) = Uuid::parse_str(p.trim()) {
            if !ids.contains(&u) {
                ids.push(u);
            }
        }
    }
    if ids.is_empty() || ids.len() > PH_MAX_IDS {
        return Err(ApiError::new(400, "ids"));
    }
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let rows = conn
        .qn(
            "SELECT a.id, a.placeholder FROM asset_vis v \
             JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
                  AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
             JOIN assets a ON a.id = v.asset_id \
             WHERE v.asset_id = ANY(%(ids)s) AND a.placeholder IS NOT NULL",
            vec![("uid", s.user_id.into()), ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()), ("ids", ids.into())],
        )
        .await?;
    let items: serde_json::Map<String, J> = rows.iter().map(|r| (r.uuid(0).to_string(), ph_url(r.obytes(1)))).collect();
    Ok(json_with(&json!({ "items": items }), &[("Cache-Control", "private, no-store")]))
}

fn vscope() -> String {
    SCOPE_SQL.replace("a.source_key", "v.source_key")
}

const IDS_SQL: &str = "SELECT v.asset_id FROM asset_vis v \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE true {scope} {cursor} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(n)s";

const SEEK_SQL: &str = "SELECT v.t, v.asset_id FROM asset_vis v \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE (v.t, v.asset_id) < (%(after_t)s, %(after_id)s) {scope} ORDER BY v.t DESC, v.asset_id DESC OFFSET %(off)s LIMIT 1";

const ROWS_SQL: &str = "SELECT a.id, a.media_type, a.width, a.height, a.effective_time, m.duration_seconds, a.placeholder, \
       a.source_key, a.relative_path, a.file_size, a.mtime_ns, a.file_ino, \
       to_hex(hashtext(a.file_size::text || ':' || a.mtime_ns::text)), \
       (a.motion_status = 'supported' AND (a.motion_source = 'embedded_range' \
            OR EXISTS (SELECT 1 FROM assets v WHERE v.id = a.motion_asset_id AND v.status IN ('active', 'processing')))) \
FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE a.id = ANY(%(ids)s)";

const COUNT_SQL: &str = "SELECT to_char(v.t AT TIME ZONE %(tz)s, 'YYYY-MM') AS m, count(*) FROM asset_vis v \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE true {scope} GROUP BY 1 ORDER BY 1 DESC";

const HEAD_SQL: &str = "SELECT count(*) FROM asset_vis v \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE true {scope}";

/// 타임라인 한 줄
#[derive(Clone)]
pub struct TRow {
    pub id: Uuid,
    pub kind: String,
    pub width: J,
    pub height: J,
    pub t: DateTime<Utc>,
    pub duration: J,
    pub placeholder: Option<Vec<u8>>,
    pub source_key: String,
    pub rel: String,
    pub size: Option<i64>,
    pub mtime: Option<i64>,
    pub ino: Option<i64>,
    pub ver: J,
    pub motion: bool,
}

pub async fn fetch_page(conn: &Db, params: &[(&str, Arg)], clause: &str) -> anyhow::Result<Vec<TRow>> {
    let sql = IDS_SQL.replace("{scope}", &vscope()).replace("{cursor}", clause);
    let ids: Vec<Uuid> = conn.qn(&sql, params.iter().map(|(k, v)| (*k, v.clone())).collect()).await?.iter().map(|r| r.uuid(0)).collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    rows_for(conn, &ids).await
}

/// 주어진 순서대로 타임라인 행을 읽는다 (없는 id 는 빠진다)
pub async fn rows_for(conn: &Db, ids: &[Uuid]) -> anyhow::Result<Vec<TRow>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let rows = conn.qn(ROWS_SQL, vec![("ids", ids.to_vec().into())]).await?;
    let mut got: std::collections::HashMap<Uuid, TRow> = std::collections::HashMap::new();
    for r in rows {
        got.insert(
            r.uuid(0),
            TRow {
                id: r.uuid(0),
                kind: r.s(1),
                width: r.v(2).to_json(),
                height: r.v(3).to_json(),
                t: r.ts(4),
                duration: r.v(5).to_json(),
                placeholder: r.obytes(6),
                source_key: r.s(7),
                rel: r.s(8),
                size: r.oi64(9),
                mtime: r.oi64(10),
                ino: r.oi64(11),
                ver: r.v(12).to_json(),
                motion: r.obool(13).unwrap_or(false),
            },
        );
    }
    Ok(ids.iter().filter_map(|i| got.remove(i)).collect())
}

pub const MONTHS_TTL: f64 = 300.0;
type ScopeKey = (i64, Option<Vec<String>>);
static MONTHS: LazyLock<TtlCache<ScopeKey, Vec<J>>> = LazyLock::new(|| TtlCache::new(256));
static HEAD: LazyLock<TtlCache<ScopeKey, i64>> = LazyLock::new(|| TtlCache::new(256));

pub async fn months_for(conn: &Db, st: &super::AppState, uid: i64, skeys: Option<Vec<String>>) -> anyhow::Result<Vec<J>> {
    let key = (uid, skeys.clone());
    if let Some(v) = MONTHS.get(&key, crate::authz::cache_ttl(MONTHS_TTL)) {
        return Ok(v);
    }
    let rows = conn
        .qn(
            &COUNT_SQL.replace("{scope}", &vscope()),
            vec![
                ("skeys", skeys.into()),
                ("uid", uid.into()),
                ("stale", st.settings.authz_list_max_stale_seconds.into()),
                ("tz", st.settings.app_timezone.clone().into()),
            ],
        )
        .await?;
    let out: Vec<J> = rows.iter().filter_map(|r| r.os(0).filter(|s| !s.is_empty()).map(|m| json!([m, r.i64(1)]))).collect();
    MONTHS.put(key, out.clone());
    Ok(out)
}

pub fn reset_months() {
    MONTHS.clear();
}

async fn timeline_head(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let skeys = ctx.scope_keys();
    let key = (s.user_id, skeys.clone());
    let n = match HEAD.get(&key, crate::authz::cache_ttl(8.0)) {
        Some(n) => n,
        None => {
            let r = conn
                .qn1(
                    &HEAD_SQL.replace("{scope}", &vscope()),
                    vec![("uid", s.user_id.into()), ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()), ("skeys", skeys.into())],
                )
                .await?;
            let n = r.map(|r| r.i64(0)).unwrap_or(0);
            HEAD.put(key, n);
            n
        }
    };
    Ok(json_with(&json!({"total": n}), &[("Cache-Control", "private, no-store")]))
}

fn iso_z(t: &DateTime<Utc>) -> String {
    crate::util::py_isoformat(t).replace("+00:00", "Z")
}

fn month_start_cursor(month: &str, tz: &str) -> (DateTime<Utc>, Uuid) {
    let y: i32 = month[..4].parse().unwrap_or(1970);
    let m: u32 = month[5..7].parse().unwrap_or(1);
    let (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let tz: chrono_tz::Tz = tz.parse().unwrap_or(chrono_tz::UTC);
    let t = tz.with_ymd_and_hms(y, m, 1, 0, 0, 0).earliest().map(|t| t.with_timezone(&Utc)).unwrap_or_else(Utc::now);
    (t, Uuid::from_u128(u128::MAX))
}

pub fn encode_cursor(t: &DateTime<Utc>, id: &Uuid) -> String {
    let raw = format!("{}|{}", crate::util::py_isoformat(t), id);
    crate::util::b64url_nopad(raw.as_bytes())
}

pub fn decode_cursor(v: &str) -> ApiResult<(DateTime<Utc>, Uuid)> {
    let bad = || ApiError::new(400, "invalid cursor");
    let raw = crate::util::b64url_decode(v).ok_or_else(bad)?;
    let s = String::from_utf8(raw).map_err(|_| bad())?;
    let (ts, id) = s.split_once('|').ok_or_else(bad)?;
    let t = DateTime::parse_from_rfc3339(ts).map_err(|_| bad())?.with_timezone(&Utc);
    let id = crate::web::parse_uuid_lenient(id).ok_or_else(bad)?;
    Ok((t, id))
}

fn month_ok(m: &str) -> bool {
    let b = m.as_bytes();
    b.len() == 7 && b[..4].iter().all(|c| c.is_ascii_digit()) && b[4] == b'-' && matches!((b[5], b[6]), (b'0', b'1'..=b'9') | (b'1', b'0'..=b'2'))
}

/// 이 쪽 사진 중 작은 썸네일(480)이 아직 없는 것의 생성 작업을 등록한다
pub async fn prefetch(pool: deadpool_postgres::Pool, rows: Vec<TRow>) {
    let r: anyhow::Result<()> = async {
        let spec = dv::Spec { type_: "thumb", size: 480 };
        let mut keys: Vec<(String, String)> = Vec::new();
        for r in &rows {
            let (Some(size), Some(mtime)) = (r.size, r.mtime) else { continue };
            let k = dv::cache_key(&r.source_key, r.ino, &r.rel, size, mtime, &spec);
            if !keys.iter().any(|(kk, _)| *kk == k) {
                keys.push((k, r.id.to_string()));
            }
        }
        if keys.is_empty() {
            return Ok(());
        }
        let missing_ph: std::collections::HashSet<String> =
            rows.iter().take(PLACEHOLDER_FIRST).filter(|r| r.placeholder.is_none()).map(|r| r.id.to_string()).collect();
        let mut conn = crate::db::get(&pool).await?;
        crate::tx!(conn, {
            let klist: Vec<String> = keys.iter().map(|k| k.0.clone()).collect();
            let ready: std::collections::HashSet<String> = conn
                .q("SELECT cache_key FROM derivatives WHERE cache_key = ANY(%s) AND status = 'ready'", crate::args![klist])
                .await?
                .iter()
                .map(|r| r.s(0))
                .collect();
            for (i, (key, aid)) in keys.iter().enumerate() {
                if missing_ph.contains(aid) {
                    jobs::enqueue(
                        &conn,
                        "placeholder",
                        &format!("placeholder:{aid}"),
                        json!({"asset_id": aid, "src": true}),
                        Enq { priority: INTERACTIVE_PRIORITY + 1, requeue_running: false, age_ms: i as f64, notify: false, ..Default::default() },
                    )
                    .await?;
                }
                if !ready.contains(key) {
                    jobs::enqueue(
                        &conn,
                        "derive",
                        &format!("derive:{aid}"),
                        json!({"asset_id": aid}),
                        Enq { priority: INTERACTIVE_PRIORITY, requeue_running: false, age_ms: i as f64, notify: false, ..Default::default() },
                    )
                    .await?;
                }
            }
            conn.exec("SELECT pg_notify(%s, '')", crate::args![jobs::JOB_CHANNEL]).await?;
            Ok(())
        })?;
        Ok(())
    }
    .await;
    if let Err(e) = r {
        tracing::warn!("prefetch failed ({e})");
    }
}

pub fn item_json(r: &TRow) -> J {
    json!({
        "id": r.id.to_string(), "type": r.kind, "width": r.width, "height": r.height, "taken_at": iso_z(&r.t),
        "duration": if r.kind == "video" { r.duration.clone() } else { J::Null },
        "ver": r.ver, "motion": r.motion,
        "placeholder": ph_url(r.placeholder.clone()),
    })
}

async fn timeline(ctx: Ctx) -> ApiResult {
    let st = ctx.st.clone();
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|c| c.chars().count() > 200).unwrap_or(false) {
        return Err(ApiError::unprocessable("cursor: too long"));
    }
    let limit = ctx.q_int_range("limit", 100, 1, 500)?;
    let month = ctx.q("month");
    if let Some(m) = &month {
        if !month_ok(m) {
            return Err(ApiError::unprocessable("month: string does not match pattern"));
        }
    }
    let skip_n = ctx.q_int_range("skip", 0, 0, 200000)?;
    let focus = ctx.q_int_range("focus", 0, 0, 500)? as usize;
    // lite=1: 목록만 (흐린 자리표시 없이, 썸네일 만들기 예약도 하지 않음). 화면이 한가할 때 목록을 미리 받을 때 쓴다.
    let lite = ctx.q("lite").as_deref() == Some("1");
    let mut after = match &cursor {
        Some(c) => Some(decode_cursor(c)?),
        None => None,
    };
    if after.is_none() {
        if let Some(m) = &month {
            after = Some(month_start_cursor(m, &st.settings.app_timezone));
        }
    }
    let conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    if after.is_none() {
        super::warm::kick(&st, &session);
    }
    let skeys = ctx.scope_keys();
    let mut params: Vec<(&str, Arg)> = vec![
        ("uid", session.user_id.into()),
        ("stale", st.settings.authz_list_max_stale_seconds.into()),
        ("n", (limit + 1).into()),
        ("skeys", skeys.clone().into()),
    ];
    if skip_n > 0 && month.is_some() && cursor.is_none() {
        let (at, aid) = after.unwrap();
        let mut p = params.clone();
        p.push(("after_t", at.into()));
        p.push(("after_id", aid.into()));
        p.push(("off", (skip_n - 1).into()));
        if let Some(r) = conn.qn1(&SEEK_SQL.replace("{scope}", &vscope()), p).await? {
            after = Some((r.ts(0), r.uuid(1)));
        }
    }
    let mut clause = "";
    if let Some((at, aid)) = after {
        clause = "AND (v.t, v.asset_id) < (%(after_t)s, %(after_id)s)";
        params.push(("after_t", at.into()));
        params.push(("after_id", aid.into()));
    }
    let deadline = Instant::now() + Duration::from_secs_f64(st.settings.timeline_refresh_budget_seconds.max(0.0));
    let mut skip: Vec<i64> = vec![0];
    let windows = [Some(3000i64), Some(20000), None];
    let mut wi = 0usize;
    let t_start = Instant::now();
    let mut rounds = 0;
    let complete;
    let mut rows;
    loop {
        rows = fetch_page(&conn, &params, clause).await?;
        let newer_than = if rows.len() > limit as usize { Some(rows[limit as usize].t) } else { None };
        let checked = match st.authz.refresh_page(&conn, &session, newer_than, &mut skip, windows[wi], after).await {
            Ok(n) => n,
            Err(RefreshErr::SessionExpired) => return err(401, "authentication required"),
            Err(RefreshErr::Db(e)) => return Err(e.into()),
        };
        if checked == 0 {
            if rows.len() <= limit as usize && windows[wi].is_some() {
                wi += 1;
                continue;
            }
            complete = skip.len() == 1;
            break;
        }
        rounds += 1;
        if Instant::now() >= deadline {
            rows = fetch_page(&conn, &params, clause).await?;
            complete = false;
            break;
        }
    }
    let elapsed = t_start.elapsed().as_secs_f64();
    if elapsed > 0.5 {
        tracing::warn!("slow timeline: {elapsed:.2}s (permission rounds={rounds}, dsm skipped={})", skip.len() - 1);
    }
    st.authz.revalidate_in_background(session.clone(), None, false);
    drop(conn);
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let mut page = rows;
    let mut total = J::Null;
    let mut months = J::Null;
    if after.is_none() {
        let r: anyhow::Result<Vec<J>> = async {
            let conn = ctx.db().await.map_err(|e| anyhow::anyhow!("db {}", e.status))?;
            months_for(&conn, &st, session.user_id, skeys.clone()).await
        }
        .await;
        match r {
            Ok(m) => {
                total = json!(m.iter().map(|x| x[1].as_i64().unwrap_or(0)).sum::<i64>());
                months = J::Array(m);
            }
            Err(e) => tracing::warn!("timeline count failed ({e})"),
        }
    }
    let mut ph_pending = false;
    if after.is_none() && !lite && !page.is_empty() {
        let head: Vec<TRow> = page.iter().take(PLACEHOLDER_FIRST).cloned().collect();
        if head.iter().any(|r| r.placeholder.is_none()) {
            let r: anyhow::Result<std::collections::HashMap<String, Vec<u8>>> = async {
                let mut conn = ctx.db().await.map_err(|e| anyhow::anyhow!("db {}", e.status))?;
                let made = crate::worker::placeholder::fill_from_thumbs(&conn, &st.settings, &head, 0.5).await?;
                let missing: Vec<String> = head.iter().filter(|r| r.placeholder.is_none() && !made.contains_key(&r.id.to_string())).map(|r| r.id.to_string()).collect();
                if !missing.is_empty() {
                    crate::tx!(conn, {
                        for (i, aid) in missing.iter().enumerate() {
                            jobs::enqueue(
                                &conn,
                                "placeholder",
                                &format!("placeholder:{aid}"),
                                json!({"asset_id": aid, "src": true}),
                                Enq { priority: INTERACTIVE_PRIORITY + 1, requeue_running: false, age_ms: i as f64, notify: false, ..Default::default() },
                            )
                            .await?;
                        }
                        conn.exec("SELECT pg_notify(%s, '')", crate::args![jobs::JOB_CHANNEL]).await?;
                        Ok(())
                    })?;
                    ph_pending = true;
                }
                Ok(made)
            }
            .await;
            match r {
                Ok(made) => {
                    for r in page.iter_mut() {
                        if let Some(d) = made.get(&r.id.to_string()) {
                            r.placeholder = Some(d.clone());
                        }
                    }
                }
                Err(e) => tracing::warn!("placeholder fill failed ({e})"),
            }
        }
    }
    let order: Vec<TRow> = if focus > 0 && focus < page.len() {
        page[focus..].iter().chain(page[..focus].iter()).cloned().collect()
    } else {
        page.clone()
    };
    if !lite {
        tokio::spawn(prefetch(st.pool.clone(), order));
    }
    let items: Vec<J> = page
        .iter()
        .map(|r| {
            let mut j = item_json(r);
            if lite {
                j["placeholder"] = J::Null;
            }
            j
        })
        .collect();
    let next = if more { page.last().map(|r| J::String(encode_cursor(&r.t, &r.id))).unwrap_or(J::Null) } else { J::Null };
    Ok(json_with(
        &json!({
            "items": items, "next_cursor": next, "complete": complete && !ph_pending,
            "timezone": st.settings.app_timezone, "total": total, "months": months,
        }),
        &[("Cache-Control", "private, no-store")],
    ))
}
