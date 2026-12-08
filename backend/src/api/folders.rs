//! 폴더 보기 (예전 api/folders.py, 읽기 전용). NAS 의 실제 폴더 구조를 기존 색인(folders·assets)으로 탐색한다.
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::extract::Path;
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::util::TtlCache;
use super::{timeline as tl, AppState};
use crate::config::{Source, HOMES_PHOTO_DIR};
use crate::db::{Arg, Db, RowExt};
use crate::sessions::AppSession;
use crate::web::*;

pub const STATS_TTL: f64 = 900.0;
const STATS_TIMEOUT_MS: i64 = 8000;
const RESOLVE_BUDGET: f64 = 2.5;
pub const RESOLVE_CAP: usize = 24;
const SLOW_LOG: f64 = 1.0;
const STATS_MAX: usize = 4096;
pub const VISIBLE: &str = "a.status IN ('active', 'processing') AND NOT a.motion_hidden";
const STATS_WAIT_S: f64 = 6.0;
const BODY_TTL: f64 = 120.0;
const BODY_MAX: usize = 400;

const FOLDER_SORTS: [&str; 6] = ["name", "direct_size", "total_size", "direct_count", "total_count", "mtime"];

fn file_sort(s: &str) -> Option<&'static str> {
    Some(match s {
        "name" => "lower(a.filename) {d}, a.id",
        "taken" => "a.capture_time {d} NULLS LAST, a.id",
        "size" => "a.file_size {d} NULLS LAST, a.id",
        "mtime" => "a.mtime_ns {d} NULLS LAST, a.id",
        "type" => "a.media_type {d}, lower(a.filename), a.id",
        _ => return None,
    })
}

pub fn routes() -> Router {
    Router::new()
        .route("/api/folders", get(roots))
        .route("/api/folders/stats", get(stats))
        .route("/api/folders/search", get(search))
        .route("/api/folders/match", axum::routing::post(matches))
        .route("/api/folders/{folder_id}/contents", get(contents))
}

#[derive(Clone)]
pub struct Stat {
    pub visible: bool,
    pub child_folders: i64,
    pub total: J,
    pub direct: J,
    pub cover: Option<Uuid>,
    pub complete: bool,
}

static CACHE: LazyLock<TtlCache<(i64, i64), Stat>> = LazyLock::new(|| TtlCache::new(STATS_MAX));
static BODIES: LazyLock<TtlCache<String, J>> = LazyLock::new(|| TtlCache::new(BODY_MAX));
static STATS_GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

pub fn reset_cache() {
    CACHE.clear();
    BODIES.clear();
    tl::reset_months();
}

pub fn body_get(key: &str) -> Option<J> {
    BODIES.get(&key.to_string(), crate::authz::cache_ttl(BODY_TTL))
}

pub fn body_put(key: String, body: J) {
    BODIES.put(key, body);
}

pub fn like(q: &str) -> String {
    q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

pub fn name_of(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or("").to_string()
}

fn cursor_in(v: Option<&str>) -> ApiResult<i64> {
    let Some(v) = v.filter(|v| !v.is_empty()) else { return Ok(0) };
    let bad = || ApiError::new(400, "invalid cursor");
    let raw = crate::util::b64url_decode(v).ok_or_else(bad)?;
    let s = String::from_utf8(raw).map_err(|_| bad())?;
    let n: i64 = s.trim().parse().map_err(|_| bad())?;
    if n < 0 {
        return Err(bad());
    }
    Ok(n)
}

fn cursor_out(n: i64) -> String {
    crate::util::b64url_nopad(n.to_string().as_bytes())
}

const SUB: &str = "WITH RECURSIVE sub(root, kid, id) AS ( \
  SELECT f.id, NULL::bigint, f.id FROM folders f WHERE f.id = ANY(%(ids)s) AND f.missing_at IS NULL \
  UNION ALL \
  SELECT s.root, COALESCE(s.kid, f.id), f.id FROM sub s JOIN folders f ON f.parent_id = s.id AND f.missing_at IS NULL) ";

const STATS_SQL: &str = "SELECT s.root, \
       count(DISTINCT s.id) FILTER (WHERE ok), \
       count(DISTINCT s.kid) FILTER (WHERE s.kid IS NOT NULL AND ok), \
       coalesce(sum(d.photos) FILTER (WHERE ok), 0), \
       coalesce(sum(d.videos) FILTER (WHERE ok), 0), \
       coalesce(sum(d.bytes) FILTER (WHERE ok), 0), \
       coalesce(sum(d.photos) FILTER (WHERE ok AND s.id = s.root), 0), \
       coalesce(sum(d.videos) FILTER (WHERE ok AND s.id = s.root), 0), \
       coalesce(sum(d.bytes) FILTER (WHERE ok AND s.id = s.root), 0), \
       NULL::uuid, \
       count(DISTINCT s.id) FILTER (WHERE NOT fresh AND coalesce(d.photos + d.videos, 0) > 0) \
FROM ( \
  SELECT s.root, s.kid, s.id, \
         (u.checked_at IS NOT NULL AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)) AS fresh, \
         (u.allowed AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)) AS ok \
  FROM sub s LEFT JOIN user_folder_access u ON u.folder_id = s.id AND u.user_id = %(uid)s \
) s \
LEFT JOIN folder_direct d ON d.folder_id = s.id \
GROUP BY s.root";

const COVER_SQL: &str = "SELECT DISTINCT ON (x.root) x.root, x.asset_id \
FROM ( \
  SELECT s.root, v.asset_id, v.t \
  FROM sub s \
  JOIN user_folder_access u ON u.folder_id = s.id AND u.user_id = %(uid)s AND u.allowed \
       AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
  CROSS JOIN LATERAL (SELECT asset_id, t FROM asset_vis v WHERE v.folder_id = s.id ORDER BY t DESC, asset_id DESC LIMIT 1) v \
) x ORDER BY x.root, x.t DESC, x.asset_id DESC";

const FOLDERS_SQL: &str = "SELECT id, source_key, relative_path, parent_id, mtime_ns, dirty FROM folders WHERE id = ANY(%s) AND missing_at IS NULL";
const KIDS_SQL: &str = "SELECT id, source_key, relative_path, parent_id, mtime_ns, dirty FROM folders WHERE parent_id = %s AND missing_at IS NULL";

/// folders 행
#[derive(Clone)]
pub struct FRow {
    pub id: i64,
    pub source_key: String,
    pub rel: String,
    pub parent_id: Option<i64>,
    pub mtime_ns: Option<i64>,
    pub dirty: bool,
}

fn frow(r: &tokio_postgres::Row) -> FRow {
    FRow { id: r.i64(0), source_key: r.s(1), rel: r.s(2), parent_id: r.oi64(3), mtime_ns: r.oi64(4), dirty: r.bool(5) }
}

fn busy(retry: &str) -> ApiError {
    ApiError::new(503, "busy").header("Retry-After", retry)
}

fn n(v: crate::db::Val) -> i64 {
    v.as_i64().unwrap_or_else(|| v.as_f64().map(|f| f as i64).unwrap_or(0))
}

/// 폴더별 {visible, child_folders, direct, total, cover, complete}. 허용된 폴더의 파일만 센다.
pub async fn stats_for(conn: &mut Db, uid: i64, stale: f64, ids: &[i64]) -> ApiResult<HashMap<i64, Stat>> {
    let mut out = HashMap::new();
    let mut todo = Vec::new();
    for &i in ids {
        match CACHE.get(&(uid, i), crate::authz::cache_ttl(STATS_TTL)) {
            Some(s) if s.complete => {
                out.insert(i, s);
            }
            _ => todo.push(i),
        }
    }
    if todo.is_empty() {
        return Ok(out);
    }
    let permit = match tokio::time::timeout(Duration::from_secs_f64(STATS_WAIT_S), STATS_GATE.acquire()).await {
        Ok(Ok(p)) => p,
        _ => {
            tracing::warn!("folder stats waited > {STATS_WAIT_S}s for a slot ids={:?}", &todo[..todo.len().min(5)]);
            return Err(busy("3"));
        }
    };
    let todo2 = todo.clone();
    let r: anyhow::Result<(Vec<tokio_postgres::Row>, Vec<tokio_postgres::Row>)> = crate::tx!(conn, {
        conn.batch(&format!("SET LOCAL statement_timeout = {STATS_TIMEOUT_MS}")).await?;
        conn.batch("SET LOCAL max_parallel_workers_per_gather = 0").await?;
        let p = || -> Vec<(&str, Arg)> { vec![("ids", todo2.clone().into()), ("uid", uid.into()), ("stale", stale.into())] };
        let rows = conn.qn(&format!("{SUB}{STATS_SQL}"), p()).await?;
        let cov = conn.qn(&format!("{SUB}{COVER_SQL}"), p()).await?;
        Ok((rows, cov))
    });
    drop(permit);
    let (rows, cov) = match r {
        Ok(v) => v,
        Err(e) if crate::db::is_query_canceled(&e) => {
            tracing::warn!("folder stats timed out (> {STATS_TIMEOUT_MS}ms) ids={:?}", &todo[..todo.len().min(5)]);
            return Err(busy("2"));
        }
        Err(e) => return Err(e.into()),
    };
    let covers: HashMap<i64, Uuid> = cov.iter().map(|r| (r.i64(0), r.uuid(1))).collect();
    for r in rows {
        let root = r.i64(0);
        let (p, v, b) = (n(r.v(3)), n(r.v(4)), n(r.v(5)));
        let (dp, dv_, db_) = (n(r.v(6)), n(r.v(7)), n(r.v(8)));
        let s = Stat {
            visible: r.i64(1) > 0,
            child_folders: r.i64(2),
            total: json!({"photos": p, "videos": v, "files": p + v, "size": b}),
            direct: json!({"photos": dp, "videos": dv_, "files": dp + dv_, "size": db_}),
            cover: covers.get(&root).copied(),
            complete: r.i64(10) == 0,
        };
        CACHE.put((uid, root), s.clone());
        out.insert(root, s);
    }
    Ok(out)
}

async fn covers_of(conn: &Db, ids: Vec<Uuid>) -> ApiResult<HashMap<Uuid, (J, Option<Vec<u8>>)>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = conn
        .q("SELECT a.id, to_hex(hashtext(a.file_size::text || ':' || a.mtime_ns::text)), a.placeholder FROM assets a WHERE a.id = ANY(%s)", crate::args![ids])
        .await?;
    Ok(rows.iter().map(|r| (r.uuid(0), (r.v(1).to_json(), r.obytes(2)))).collect())
}

fn stat_json(s: &Stat, covers: &HashMap<Uuid, (J, Option<Vec<u8>>)>) -> J {
    let cover = match s.cover {
        Some(c) => {
            let (ver, ph) = covers.get(&c).cloned().unwrap_or((J::Null, None));
            json!({"id": c.to_string(), "ver": ver, "placeholder": ph_url(ph)})
        }
        None => J::Null,
    };
    json!({"child_folders": s.child_folders, "direct": s.direct, "total": s.total, "complete": s.complete, "cover": cover})
}

fn tile(f: &FRow) -> J {
    json!({"id": f.id, "name": name_of(&f.rel), "modified_at": iso_ns(f.mtime_ns), "scan": if f.dirty { "dirty" } else { "ok" }, "stats": J::Null})
}

pub fn iso_ns(ns: Option<i64>) -> J {
    match ns {
        None => J::Null,
        Some(ns) => J::String(crate::util::py_isoformat(&crate::util::ts_from_epoch(ns as f64 / 1e9)).replace("+00:00", "Z")),
    }
}

fn now_iso() -> String {
    crate::util::py_isoformat(&chrono::Utc::now()).replace("+00:00", "Z")
}

// ---------------------------------------------------------------- 가벼운 표시 판정

async fn self_state(conn: &Db, uid: i64, stale: f64, ids: &[i64]) -> ApiResult<HashMap<i64, Option<bool>>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = conn
        .q(
            "SELECT folder_id, allowed FROM user_folder_access WHERE user_id = %s AND folder_id = ANY(%s) \
             AND checked_at > now() - make_interval(secs => %s::float8)",
            crate::args![uid, ids.to_vec(), stale],
        )
        .await?;
    let known: HashMap<i64, bool> = rows.iter().map(|r| (r.i64(0), r.bool(1))).collect();
    Ok(ids.iter().map(|i| (*i, known.get(i).copied())).collect())
}

async fn desc_allowed(conn: &Db, uid: i64, stale: f64, ids: &[i64]) -> ApiResult<HashSet<i64>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let rows = conn
        .qn(
            &format!(
                "{SUB}SELECT DISTINCT s.root FROM sub s JOIN user_folder_access u ON u.folder_id = s.id AND u.user_id = %(uid)s AND u.allowed \
                 AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) WHERE s.id <> s.root"
            ),
            vec![("ids", ids.to_vec().into()), ("uid", uid.into()), ("stale", stale.into())],
        )
        .await?;
    Ok(rows.iter().map(|r| r.i64(0)).collect())
}

/// 판정이 없는 폴더를 DSM 에 동시에 묻는다. 예산을 넘으면 기다리지 않고 None (끝나면 스스로 저장한다).
pub async fn resolve_many(st: &AppState, s: &AppSession, ids: &[i64]) -> HashMap<i64, Option<bool>> {
    let mut out: HashMap<i64, Option<bool>> = ids.iter().map(|i| (*i, None)).collect();
    if ids.is_empty() {
        return out;
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    for &i in ids.iter().take(RESOLVE_CAP) {
        let authz = st.authz.clone();
        let s = s.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            let r = authz.resolve(&s, i).await;
            let _ = tx.send((i, r));
        });
    }
    drop(tx);
    let deadline = tokio::time::Instant::now() + Duration::from_secs_f64(RESOLVE_BUDGET);
    loop {
        match tokio::time::timeout_at(deadline, rx.recv()).await {
            Ok(Some((i, Ok(v)))) => {
                out.insert(i, Some(v));
            }
            Ok(Some((_, Err(e)))) => tracing::warn!("folder resolve failed ({e})"),
            Ok(None) | Err(_) => break,
        }
    }
    out
}

async fn visible_ids(st: &AppState, s: &AppSession, rows: &[FRow]) -> ApiResult<(HashSet<i64>, bool)> {
    let stale = st.settings.authz_list_max_stale_seconds;
    let ids: Vec<i64> = rows.iter().filter(|r| st.authz.candidate(&r.source_key, &r.rel, s)).map(|r| r.id).collect();
    let mut state = {
        let conn = crate::db::get(&st.pool).await?;
        self_state(&conn, s.user_id, stale, &ids).await?
    };
    let unknown: Vec<i64> = ids.iter().filter(|i| state[i].is_none()).copied().collect();
    if !unknown.is_empty() {
        state.extend(resolve_many(st, s, &unknown).await);
    }
    let complete = state.values().all(|v| v.is_some());
    let mut allowed: HashSet<i64> = state.iter().filter(|(_, v)| **v == Some(true)).map(|(k, _)| *k).collect();
    let denied: Vec<i64> = state.iter().filter(|(_, v)| **v == Some(false)).map(|(k, _)| *k).collect();
    if !denied.is_empty() {
        let conn = crate::db::get(&st.pool).await?;
        allowed.extend(desc_allowed(&conn, s.user_id, stale, &denied).await?);
    }
    Ok((allowed, complete))
}

fn kick(st: &AppState, s: &AppSession) {
    st.authz.revalidate_in_background(s.clone(), None, false);
}

// ---------------------------------------------------------------- 시작 폴더 · 브레드크럼

pub fn scope_keys_of(st: &AppState, scope: Option<&str>) -> Option<Vec<String>> {
    crate::config::scope_keys(&st.settings, scope?)
}

/// (folders 행, 소스, 라벨). 공유 = 루트, 개인 = homes/<계정>/Photos (home 소스는 루트).
pub async fn entry_rows(st: &AppState, s: &AppSession, skeys: Option<&Vec<String>>) -> ApiResult<Vec<(FRow, Source, String)>> {
    let keys: Vec<String> = skeys.cloned().filter(|k| !k.is_empty()).unwrap_or_else(|| st.settings.sources.iter().map(|x| x.key.clone()).collect());
    let conn = crate::db::get(&st.pool).await?;
    let mut out: Vec<(FRow, Source)> = Vec::new();
    // 앱 폴더의 개인 폴더가 아직 없는 계정(업그레이드 뒤 로그인을 유지한 시놀로지 계정 등): 만들고 worker 가 색인하게 한다
    let mut need_scan: Vec<String> = Vec::new();
    for src in st.settings.sources.iter().filter(|x| keys.contains(&x.key)) {
        let row = if src.type_ == "homes" {
            conn.q1(
                "SELECT id, source_key, relative_path, parent_id, mtime_ns, dirty FROM folders WHERE source_key = %s \
                 AND lower(relative_path) = lower(%s) AND missing_at IS NULL",
                crate::args![src.key.clone(), if src.flat { s.account.clone() } else { format!("{}/{}", s.account, HOMES_PHOTO_DIR) }],
            )
            .await?
        } else {
            conn.q1(
                "SELECT id, source_key, relative_path, parent_id, mtime_ns, dirty FROM folders WHERE source_key = %s \
                 AND relative_path = '' AND parent_id IS NULL AND missing_at IS NULL",
                crate::args![src.key.clone()],
            )
            .await?
        };
        if let Some(r) = row {
            let f = frow(&r);
            if st.authz.candidate(&f.source_key, &f.rel, s) {
                out.push((f, src.clone()));
            }
        } else if src.local && src.flat {
            if let Some(l) = st.dsm.local() {
                l.ensure_home(&s.account);
            }
            need_scan.push(src.key.clone());
        }
    }
    for key in need_scan {
        let _ = crate::jobs::enqueue(
            &conn,
            "sync_dir",
            &format!("sync_dir:{key}:"),
            json!({"source_key": key, "relative_path": ""}),
            crate::jobs::Enq { priority: crate::worker::sync::SCAN_JOB_PRIORITY, ..Default::default() },
        )
        .await;
    }
    // 0.80.5 (사용자 요청): 폴더 탭과 올릴 폴더 고르기 모두 경로명 그대로. homes/<아이디>, photo, library
    let mut res: Vec<(FRow, Source, String)> = out.iter().map(|(f, src)| (f.clone(), src.clone(), path_label(src, &s.account))).collect();
    res.sort_by_key(|r| r.1.type_ == "shared");
    Ok(res)
}

pub async fn crumbs(conn: &Db, fid: i64, entries: &HashMap<i64, String>) -> ApiResult<Vec<J>> {
    let rows = conn
        .q(
            "WITH RECURSIVE up(id, parent_id, source_key, relative_path, d) AS ( \
             SELECT id, parent_id, source_key, relative_path, 0 FROM folders WHERE id = %s \
             UNION ALL SELECT f.id, f.parent_id, f.source_key, f.relative_path, u.d + 1 FROM up u JOIN folders f ON f.id = u.parent_id) \
             SELECT id, source_key, relative_path FROM up ORDER BY d DESC",
            crate::args![fid],
        )
        .await?;
    let out: Vec<J> = rows
        .iter()
        .map(|r| {
            let id = r.i64(0);
            let name = entries.get(&id).cloned().unwrap_or_else(|| if r.s(2).is_empty() { r.s(1) } else { name_of(&r.s(2)) });
            let mut o = json!({"id": id, "name": name});
            if entries.contains_key(&id) {
                o["entry"] = J::Bool(true);
            }
            o
        })
        .collect();
    for (i, c) in out.iter().enumerate() {
        if entries.contains_key(&c["id"].as_i64().unwrap_or(-1)) {
            return Ok(out[i..].to_vec());
        }
    }
    Ok(out)
}

/// 0.80.3 (사용자 요청): 올릴 폴더는 경로명 그대로 보인다. 시놀로지 개인 = homes/<아이디>, 공유 = 공유 폴더 이름(photo), 앱 폴더 = library
pub fn path_label(src: &Source, account: &str) -> String {
    if src.local {
        "library".to_string()
    } else if src.type_ == "homes" || src.type_ == "home" {
        format!("homes/{}", account.to_lowercase())
    } else {
        src.dsm_path.trim_matches('/').to_string()
    }
}

pub fn crumb_names(c: &[J]) -> Vec<J> {
    c.iter().map(|x| x["name"].clone()).collect()
}

async fn session_of(ctx: &Ctx) -> ApiResult<AppSession> {
    let conn = ctx.db().await?;
    ctx.require_session(&conn).await
}

pub fn roots_key(uid: i64, skeys: Option<&Vec<String>>) -> String {
    format!("roots|{uid}|{}", skeys.map(|k| k.join(",")).unwrap_or_default())
}

async fn roots(ctx: Ctx) -> ApiResult {
    let s = session_of(&ctx).await?;
    super::warm::kick(&ctx.st, &s);
    let skeys = ctx.scope_keys();
    let key = roots_key(s.user_id, skeys.as_ref());
    let body = match body_get(&key) {
        Some(b) => b,
        None => {
            let b = roots_body(&ctx.st, &s, skeys.as_ref()).await?;
            if b["complete"] == J::Bool(true) {
                body_put(key, b.clone());
            }
            b
        }
    };
    Ok(json_with(&body, &[("Cache-Control", "private, no-store")]))
}

pub async fn roots_body(st: &AppState, s: &AppSession, skeys: Option<&Vec<String>>) -> ApiResult<J> {
    let t0 = Instant::now();
    let mut secs = Vec::new();
    let mut complete = true;
    for (row, src, label) in entry_rows(st, s, skeys).await? {
        let kids: Vec<FRow> = {
            let conn = crate::db::get(&st.pool).await?;
            conn.q(KIDS_SQL, crate::args![row.id]).await?.iter().map(frow).collect()
        };
        let mut all = kids.clone();
        all.push(row.clone());
        let (vis, comp) = visible_ids(st, s, &all).await?;
        complete = complete && comp;
        let mut tiles: Vec<J> = kids.iter().filter(|k| vis.contains(&k.id)).map(tile).collect();
        tiles.sort_by_key(|t| crate::util::casefold(t["name"].as_str().unwrap_or("")));
        secs.push(json!({
            "id": row.id, "key": src.key, "kind": if src.type_ == "shared" { "shared" } else { "personal" }, "label": label,
            "place": if src.local { "app" } else if src.type_ == "shared" { "shared" } else { "nas" },
            "path_label": path_label(&src, &s.account),
            "visible": vis.contains(&row.id), "folders": tiles,
        }));
    }
    if !complete {
        kick(st, s);
    }
    log_slow("roots", t0, &format!("sections={} complete={complete}", secs.len()));
    Ok(json!({
        "folder": J::Null, "breadcrumbs": [], "sections": secs, "folders": [],
        "files": {"items": [], "next_cursor": J::Null, "can_read": false},
        "complete": complete, "stats_updated_at": now_iso(),
    }))
}

fn log_slow(what: &str, t0: Instant, kw: &str) {
    let dt = t0.elapsed().as_secs_f64();
    if dt >= SLOW_LOG {
        tracing::warn!("folder view slow: {what} {dt:.2}s {kw}");
    } else {
        tracing::info!("folder view: {what} {dt:.3}s {kw}");
    }
}

async fn stats(ctx: Ctx) -> ApiResult {
    let t0 = Instant::now();
    let ids = ctx.q("ids").ok_or_else(|| ApiError::unprocessable("ids: field required"))?;
    if ids.is_empty() || ids.chars().count() > 600 {
        return Err(ApiError::unprocessable("ids: invalid length"));
    }
    let mut want: Vec<i64> = Vec::new();
    for x in ids.split(',').filter(|x| !x.is_empty()) {
        let v: i64 = x.trim().parse().map_err(|_| ApiError::new(400, "invalid ids"))?;
        if !want.contains(&v) {
            want.push(v);
        }
    }
    want.sort();
    if want.is_empty() || want.len() > 40 || want[0] < 1 {
        return err(400, "invalid ids");
    }
    let s = session_of(&ctx).await?;
    let stale = ctx.st.settings.authz_list_max_stale_seconds;
    let mut conn = ctx.db().await?;
    let st = stats_for(&mut conn, s.user_id, stale, &want).await?;
    let covers = covers_of(&conn, st.values().filter_map(|x| x.cover).collect()).await?;
    drop(conn);
    let mut out = serde_json::Map::new();
    let mut keys: Vec<&i64> = st.keys().collect();
    keys.sort();
    for i in keys {
        let v = &st[i];
        if v.visible {
            out.insert(i.to_string(), stat_json(v, &covers));
        }
    }
    if st.values().any(|v| !v.complete) {
        kick(&ctx.st, &s);
    }
    log_slow("stats", t0, &format!("n={}", want.len()));
    let hidden: Vec<i64> = want.iter().filter(|i| st.get(i).map(|v| !v.visible).unwrap_or(true)).copied().collect();
    Ok(json_with(&json!({"stats": out, "hidden": hidden}), &[("Cache-Control", "private, no-store")]))
}

async fn can_read(st: &AppState, s: &AppSession, fid: i64) -> ApiResult<bool> {
    let quick = {
        let conn = crate::db::get(&st.pool).await?;
        let authz = st.authz.clone();
        let s2 = s.clone();
        let cb = move |x: i64| authz.revalidate_folder(s2.clone(), x);
        st.authz.quick_decision(&conn, s, fid, Some(&cb)).await
    };
    Ok(match quick {
        Some(v) => v,
        None => st.authz.resolve(s, fid).await?,
    })
}

const FILE_COLS: &str = "a.id, a.media_type, a.width, a.height, a.effective_time, m.duration_seconds, \
 to_hex(hashtext(a.file_size::text || ':' || a.mtime_ns::text)), \
 (a.motion_status = 'supported' AND (a.motion_source = 'embedded_range' \
    OR EXISTS (SELECT 1 FROM assets v WHERE v.id = a.motion_asset_id AND v.status IN ('active', 'processing')))), \
 a.filename, a.file_size, a.capture_time, a.mtime_ns, a.placeholder, a.source_key, a.relative_path, a.file_ino";

pub fn file_items(rows: &[tokio_postgres::Row]) -> Vec<J> {
    rows.iter()
        .map(|r| {
            let kind = r.s(1);
            json!({
                "id": r.uuid(0).to_string(), "type": kind, "width": r.v(2).to_json(), "height": r.v(3).to_json(),
                "taken_at": crate::util::py_isoformat(&r.ts(4)).replace("+00:00", "Z"),
                "duration": if kind == "video" { r.v(5).to_json() } else { J::Null },
                "ver": r.v(6).to_json(), "motion": r.obool(7).unwrap_or(false),
                "name": r.v(8).to_json(), "size": r.v(9).to_json(), "captured": !r.v(10).is_null(),
                "modified_at": iso_ns(r.oi64(11)),
                "placeholder": ph_url(r.obytes(12)),
            })
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn contents_key(uid: i64, fid: i64, offset: i64, limit: i64, sort: &str, order: &str, fsort: &str, forder: &str, kind: &str, show: &str, q: &str, deep: bool, skeys: Option<&Vec<String>>) -> String {
    format!(
        "c|{uid}|{fid}|{offset}|{limit}|{sort}|{order}|{fsort}|{forder}|{kind}|{show}|{q}|{deep}|{}",
        skeys.map(|k| k.join(",")).unwrap_or_default()
    )
}

fn pat_ok(v: &str, allowed: &[&str]) -> bool {
    allowed.contains(&v)
}

async fn contents(Path(folder_id): Path<String>, ctx: Ctx) -> ApiResult {
    let folder_id: i64 = folder_id.parse().map_err(|_| ApiError::unprocessable("folder_id: invalid integer"))?;
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|c| c.chars().count() > 60).unwrap_or(false) {
        return Err(ApiError::unprocessable("cursor: too long"));
    }
    let limit = ctx.q_int_range("limit", 100, 1, 200)?;
    let sort = ctx.q("sort").unwrap_or_else(|| "name".into());
    let order = ctx.q("order").unwrap_or_else(|| "asc".into());
    let fsort = ctx.q("fsort").unwrap_or_else(|| "name".into());
    let forder = ctx.q("forder").unwrap_or_else(|| "asc".into());
    let kind = ctx.q("kind").unwrap_or_else(|| "all".into());
    let show = ctx.q("show").unwrap_or_else(|| "all".into());
    let q = ctx.q("q");
    // 0.88.9 (앱 0.21.22): deep=1 이면 files 에 하위 폴더 전체의 사진·동영상까지 (folders 는 그대로 바로 아래만)
    let deep = ctx.q("deep").as_deref() == Some("1");
    if !pat_ok(&order, &["asc", "desc"]) || !pat_ok(&forder, &["asc", "desc"]) || !pat_ok(&kind, &["all", "photo", "video"]) || !pat_ok(&show, &["all", "folders", "files"]) {
        return Err(ApiError::unprocessable("string does not match pattern"));
    }
    if q.as_ref().map(|x| x.chars().count() > 100).unwrap_or(false) {
        return Err(ApiError::unprocessable("q: too long"));
    }
    if file_sort(&sort).is_none() || !FOLDER_SORTS.contains(&fsort.as_str()) {
        return err(400, "invalid sort");
    }
    if folder_id < 1 {
        return err(400, "invalid folder id");
    }
    let offset = cursor_in(cursor.as_deref())?;
    let s = session_of(&ctx).await?;
    let skeys = ctx.scope_keys();
    let qs = q.clone().unwrap_or_default();
    let key = contents_key(s.user_id, folder_id, offset, limit, &sort, &order, &fsort, &forder, &kind, &show, &qs, deep, skeys.as_ref());
    let body = match body_get(&key) {
        Some(b) => b,
        None => {
            let b = contents_body(&ctx.st, &s, skeys.as_ref(), folder_id, offset, limit, &sort, &order, &fsort, &forder, &kind, &show, q.as_deref(), deep).await?;
            if b["complete"] == J::Bool(true) && q.as_deref().unwrap_or("").is_empty() {
                body_put(key, b.clone());
            }
            b
        }
    };
    Ok(json_with(&body, &[("Cache-Control", "private, no-store")]))
}

#[allow(clippy::too_many_arguments)]
pub async fn contents_body(
    st: &AppState,
    s: &AppSession,
    skeys: Option<&Vec<String>>,
    folder_id: i64,
    offset: i64,
    limit: i64,
    sort: &str,
    order: &str,
    fsort: &str,
    forder: &str,
    kind: &str,
    show: &str,
    q: Option<&str>,
    deep: bool,
) -> ApiResult<J> {
    let t0 = Instant::now();
    let q = q.filter(|x| !x.is_empty());
    let f = {
        let conn = crate::db::get(&st.pool).await?;
        conn.q1(FOLDERS_SQL, crate::args![vec![folder_id]]).await?.map(|r| frow(&r))
    };
    let Some(f) = f else { return err(404, "folder not found") };
    let (vis, mut complete) = visible_ids(st, s, std::slice::from_ref(&f)).await?;
    if !vis.contains(&f.id) {
        tracing::warn!("folder denied folder={folder_id} user={}", s.user_id);
        return err(404, "folder not found");
    }
    let ents: HashMap<i64, String> = entry_rows(st, s, skeys).await?.into_iter().map(|(r, _, l)| (r.id, l)).collect();
    let mut tiles: Vec<J> = Vec::new();
    if offset == 0 && show != "files" {
        let mut kids: Vec<FRow> = {
            let conn = crate::db::get(&st.pool).await?;
            conn.q(KIDS_SQL, crate::args![folder_id]).await?.iter().map(frow).collect()
        };
        if let Some(q) = q {
            let ql = crate::util::casefold(q);
            kids.retain(|k| crate::util::casefold(&name_of(&k.rel)).contains(&ql));
        }
        let (kv, kc) = visible_ids(st, s, &kids).await?;
        complete = complete && kc;
        tiles = kids.iter().filter(|k| kv.contains(&k.id)).map(tile).collect();
        if fsort == "mtime" {
            let mut have: Vec<J> = tiles.iter().filter(|t| !t["modified_at"].is_null()).cloned().collect();
            have.sort_by(|a, b| a["modified_at"].as_str().cmp(&b["modified_at"].as_str()));
            if forder == "desc" {
                have.reverse();
            }
            let none: Vec<J> = tiles.iter().filter(|t| t["modified_at"].is_null()).cloned().collect();
            tiles = have.into_iter().chain(none).collect();
        } else {
            tiles.sort_by_key(|t| crate::util::casefold(t["name"].as_str().unwrap_or("")));
            if forder == "desc" && fsort == "name" {
                tiles.reverse();
            }
        }
    }
    let crumbs_v = {
        let conn = crate::db::get(&st.pool).await?;
        crumbs(&conn, folder_id, &ents).await?
    };
    let readable = if show != "folders" { can_read(st, s, folder_id).await? } else { false };
    let mut items: Vec<J> = Vec::new();
    let mut nxt = J::Null;
    if readable {
        let mut wh = vec!["a.folder_id = %(fid)s".to_string(), VISIBLE.to_string()];
        let mut p: Vec<(&str, Arg)> = vec![("fid", folder_id.into()), ("n", (limit + 1).into()), ("o", offset.into())];
        if deep {
            // 하위 폴더는 검색의 subtree 와 같게 찾고, 그 폴더마다 내 접근 기록(user_folder_access)이 있는 것만 넣는다. 이 폴더 자체는 위에서 can_read 로 확인했다
            wh[0] = "(a.folder_id = %(fid)s OR a.folder_id IN (WITH RECURSIVE t(id) AS (SELECT id FROM folders WHERE parent_id = %(fid)s AND missing_at IS NULL                      UNION ALL SELECT f.id FROM t JOIN folders f ON f.parent_id = t.id AND f.missing_at IS NULL)                      SELECT t.id FROM t JOIN user_folder_access u ON u.folder_id = t.id AND u.user_id = %(uid)s AND u.allowed                      AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)))"
                .into();
            p.push(("uid", s.user_id.into()));
            p.push(("stale", st.settings.authz_list_max_stale_seconds.into()));
        }
        if kind == "photo" {
            wh.push("a.media_type = 'image'".into());
        } else if kind == "video" {
            wh.push("a.media_type = 'video'".into());
        }
        if let Some(q) = q {
            wh.push("a.filename ILIKE %(q)s ESCAPE '\\'".into());
            p.push(("q", format!("%{}%", like(q)).into()));
        }
        let ord = file_sort(sort).unwrap().replace("{d}", if order == "desc" { "DESC" } else { "ASC" });
        let sql = format!(
            "SELECT {FILE_COLS} FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE {} ORDER BY {ord} LIMIT %(n)s OFFSET %(o)s",
            wh.join(" AND ")
        );
        let mut rows = {
            let conn = crate::db::get(&st.pool).await?;
            conn.qn(&sql, p).await?
        };
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        items = file_items(&rows);
        if more {
            nxt = J::String(cursor_out(offset + limit));
        }
        let pre: Vec<tl::TRow> = rows
            .iter()
            .map(|r| tl::TRow {
                id: r.uuid(0),
                kind: r.s(1),
                width: J::Null,
                height: J::Null,
                t: chrono::Utc::now(),
                duration: J::Null,
                placeholder: r.obytes(12),
                source_key: r.s(13),
                rel: r.s(14),
                size: r.oi64(9),
                mtime: r.oi64(11),
                ino: r.oi64(15),
                ver: J::Null,
                motion: false,
            })
            .collect();
        tokio::spawn(tl::prefetch(st.pool.clone(), pre));
    }
    if !complete {
        kick(st, s);
    }
    log_slow("contents", t0, &format!("folder={folder_id} offset={offset} kids={} complete={complete}", tiles.len()));
    let fname = ents.get(&folder_id).cloned().unwrap_or_else(|| {
        let n = name_of(&f.rel);
        if n.is_empty() {
            f.source_key.clone()
        } else {
            n
        }
    });
    Ok(json!({
        "can_deep": true,
        "folder": {"id": folder_id, "name": fname, "is_root": ents.contains_key(&folder_id), "modified_at": iso_ns(f.mtime_ns), "scan": if f.dirty { "dirty" } else { "ok" }},
        "breadcrumbs": crumbs_v,
        "root_path": st.settings.source(&f.source_key).map(|x| path_label(x, &s.account)),
        "folders": if offset == 0 { J::Array(tiles) } else { J::Null },
        "files": {"items": items, "next_cursor": nxt, "can_read": readable},
        "complete": complete, "stats_updated_at": now_iso(),
    }))
}

async fn search(ctx: Ctx) -> ApiResult {
    let q = ctx.q("q").filter(|x| !x.is_empty()).ok_or_else(|| ApiError::unprocessable("q: field required"))?;
    if q.chars().count() > 100 {
        return Err(ApiError::unprocessable("q: too long"));
    }
    let scope = ctx.q("scope").unwrap_or_else(|| "all".into());
    let kind = ctx.q("kind").unwrap_or_else(|| "all".into());
    if !pat_ok(&scope, &["folder", "subtree", "all"]) || !pat_ok(&kind, &["all", "folder", "photo", "video"]) {
        return Err(ApiError::unprocessable("string does not match pattern"));
    }
    let folder_id = ctx.q_int_opt("folder_id")?;
    if folder_id.map(|f| f < 1).unwrap_or(false) {
        return Err(ApiError::unprocessable("folder_id: out of range"));
    }
    let limit = ctx.q_int_range("limit", 60, 1, 100)?;
    if scope != "all" && folder_id.is_none() {
        return err(400, "folder_id required");
    }
    let st = ctx.st.clone();
    let s = session_of(&ctx).await?;
    // 0.72.11: sc=personal|shared 면 그 범위의 소스(개인/공유)만 찾는다 (scope 는 폴더 안 검색 범위라 따로 둔다)
    let skeys = scope_keys_of(&st, ctx.q("sc").as_deref());
    let stale = st.settings.authz_list_max_stale_seconds;
    let labels: HashMap<i64, String> = entry_rows(&st, &s, None).await?.into_iter().map(|(r, _, l)| (r.id, l)).collect();
    let pat = format!("%{}%", like(&q));
    let acc = "JOIN user_folder_access u ON u.folder_id = a.folder_id AND u.user_id = %(uid)s AND u.allowed \
               AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)";
    let p = || -> Vec<(&str, Arg)> {
        vec![("uid", s.user_id.into()), ("stale", stale.into()), ("pat", pat.clone().into()), ("n", limit.into()), ("fid", folder_id.into()), ("skeys", skeys.clone().into())]
    };
    let mut conn = ctx.db().await?;
    let mut res_folders: Vec<J> = Vec::new();
    let mut res_files: Vec<J> = Vec::new();
    if let Some(fid) = folder_id {
        let stv = stats_for(&mut conn, s.user_id, stale, &[fid]).await?;
        if !stv.get(&fid).map(|x| x.visible).unwrap_or(false) {
            return err(404, "folder not found");
        }
    }
    let sub = "(WITH RECURSIVE t(id) AS (SELECT id FROM folders WHERE id = %(fid)s UNION ALL SELECT f.id FROM t JOIN folders f ON f.parent_id = t.id AND f.missing_at IS NULL) SELECT id FROM t)";
    let (scope_f, scope_a) = match scope.as_str() {
        "folder" => ("f.parent_id = %(fid)s".to_string(), "a.folder_id = %(fid)s".to_string()),
        "subtree" => (format!("f.parent_id IN {sub}"), format!("a.folder_id IN {sub}")),
        _ => ("TRUE".to_string(), "TRUE".to_string()),
    };
    if kind == "all" || kind == "folder" {
        let cand: Vec<FRow> = conn
            .qn(
                &format!(
                    "SELECT f.id, f.source_key, f.relative_path, f.parent_id, f.mtime_ns, f.dirty FROM folders f \
                     WHERE f.missing_at IS NULL AND f.relative_path <> '' AND {scope_f} AND (%(skeys)s::text[] IS NULL OR f.source_key = ANY(%(skeys)s)) \
                     AND substring(f.relative_path from '[^/]*$') ILIKE %(pat)s ESCAPE '\\' LIMIT 300"
                ),
                p(),
            )
            .await?
            .iter()
            .map(frow)
            .collect();
        let ids: Vec<i64> = cand.iter().map(|c| c.id).collect();
        let stv = stats_for(&mut conn, s.user_id, stale, &ids).await?;
        for c in &cand {
            if let Some(x) = stv.get(&c.id) {
                if x.visible && res_folders.len() < limit as usize {
                    let path = match c.parent_id {
                        Some(pid) => crumb_names(&crumbs(&conn, pid, &labels).await?),
                        None => vec![],
                    };
                    res_folders.push(json!({"id": c.id, "name": name_of(&c.rel), "parent_id": c.parent_id, "total": x.total, "path": path}));
                }
            }
        }
    }
    if kind != "folder" {
        let tcond = match kind.as_str() {
            "photo" => "AND a.media_type = 'image'",
            "video" => "AND a.media_type = 'video'",
            _ => "",
        };
        let rows = conn
            .qn(
                &format!(
                    "SELECT {FILE_COLS}, a.folder_id FROM assets a {acc} LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE {VISIBLE} AND {scope_a} {tcond} AND (%(skeys)s::text[] IS NULL OR a.source_key = ANY(%(skeys)s)) \
                     AND a.filename ILIKE %(pat)s ESCAPE '\\' ORDER BY lower(a.filename), a.id LIMIT %(n)s"
                ),
                p(),
            )
            .await?;
        res_files = file_items(&rows);
        let mut paths: HashMap<i64, Vec<J>> = HashMap::new();
        for r in &rows {
            let fid = r.i64(16);
            if let std::collections::hash_map::Entry::Vacant(e) = paths.entry(fid) {
                e.insert(crumb_names(&crumbs(&conn, fid, &labels).await?));
            }
        }
        for (it, r) in res_files.iter_mut().zip(rows.iter()) {
            let fid = r.i64(16);
            it["folder_id"] = json!(fid);
            it["path"] = J::Array(paths[&fid].clone());
        }
    }
    Ok(json_with(&json!({"folders": res_folders, "files": res_files, "complete": true}), &[("Cache-Control", "private, no-store")]))
}

pub const MATCH_MAX: usize = 2000;

/// 0.85.2: 이름(대소문자까지)과 크기가 똑같은 파일이 볼 수 있는 폴더에 있는지 한꺼번에 묻는다 (앱의 기기 공간 확보).
/// 몸통 {"items": [{"name", "size"}, ...]} → {"found": [있는 항목의 순번]}. 접근 검사는 search 와 같고, 보기 범위는 쓰지 않는다.
/// 0.85.3: 항목에 taken(밀리초 epoch)·w·h 가 있으면 이름이 달라도 크기·촬영 시각(같은 초)·가로세로(뒤바뀜 허용)가 같으면 같은 사진으로 본다.
/// 가로세로 뒤바뀜: 서버 값은 EXIF 방향을 반영하고 기기(MediaStore) 값은 회전 전일 수 있다.
/// 0.85.3: 라이브 포토로 바꿔 올린 사진은 live_origins(원본 이름·크기 → 바꾼 사진 크기·촬영 시각) 기록과 MOV 짝(sidecar_file)으로 찾는다.
/// DB 색인(assets_filename_size_idx, assets_size_time_idx, live_origins_orig_idx)만 읽고 사진 파일은 읽지 않는다.
async fn matches(ctx: Ctx, body: bytes::Bytes) -> ApiResult {
    let items = parse_json_body(&body)?.get("items").and_then(|v| v.as_array()).cloned().ok_or_else(|| ApiError::unprocessable("items: field required"))?;
    if items.len() > MATCH_MAX {
        return Err(ApiError::unprocessable("items: too many"));
    }
    let mut names: Vec<String> = Vec::with_capacity(items.len());
    let mut sizes: Vec<i64> = Vec::with_capacity(items.len());
    // 0.85.3: 선택 필드 taken(밀리초 epoch)·w·h. 셋 다 있을 때만 "이름이 달라도 같은 사진" 기준에 쓴다.
    let (mut secs, mut ws, mut hs) = (Vec::with_capacity(items.len()), Vec::with_capacity(items.len()), Vec::with_capacity(items.len()));
    for it in &items {
        let (Some(n), Some(z)) = (it.get("name").and_then(|v| v.as_str()), it.get("size").and_then(|v| v.as_i64())) else {
            return Err(ApiError::unprocessable("items: name, size required"));
        };
        if n.is_empty() || n.chars().count() > 400 {
            return Err(ApiError::unprocessable("items: bad name"));
        }
        names.push(n.to_string());
        sizes.push(z);
        let num = |k: &str| it.get(k).and_then(|v| v.as_i64());
        let extra = match (num("taken"), num("w"), num("h")) {
            (Some(t), Some(w), Some(h)) if w > 0 && h > 0 => Some((t.div_euclid(1000), w, h)),
            _ => None,
        };
        secs.push(Arg::from(extra.map(|e| e.0)));
        ws.push(Arg::from(extra.map(|e| e.1)));
        hs.push(Arg::from(extra.map(|e| e.2)));
    }
    let s = session_of(&ctx).await?;
    let conn = ctx.db().await?;
    let rows = conn
        .qn(
            &format!(
                "WITH i AS (SELECT * FROM unnest(%(names)s::text[], %(sizes)s::int8[], %(secs)s::int8[], %(ws)s::int8[], %(hs)s::int8[]) \
                   WITH ORDINALITY AS i(name, size, sec, w, h, ord)), \
                 k AS (SELECT i.ord, i.size AS fsize, i.name AS fname, to_timestamp(i.sec) AS t0, i.w, i.h, false AS live FROM i \
                   UNION ALL \
                   SELECT i.ord, l.conv_size, NULL, date_trunc('second', l.capture_time), NULL, NULL, true FROM i \
                   JOIN live_origins l ON l.orig_name = i.name AND l.orig_size = i.size WHERE l.capture_time IS NOT NULL) \
                 SELECT DISTINCT k.ord - 1 FROM k \
                 JOIN assets a ON a.file_size = k.fsize AND (a.filename = k.fname OR (k.t0 IS NOT NULL \
                   AND a.capture_time >= k.t0 AND a.capture_time < k.t0 + interval '1 second' \
                   AND (k.live OR (a.width = k.w AND a.height = k.h) OR (a.width = k.h AND a.height = k.w)))) \
                   AND (NOT k.live OR (a.motion_status = 'supported' AND a.motion_source = 'sidecar_file')) \
                 JOIN user_folder_access u ON u.folder_id = a.folder_id AND u.user_id = %(uid)s AND u.allowed \
                 AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
                 WHERE {VISIBLE} ORDER BY 1"
            ),
            vec![
                ("names", names.into()),
                ("sizes", sizes.into()),
                ("secs", Arg::Arr(secs)),
                ("ws", Arg::Arr(ws)),
                ("hs", Arg::Arr(hs)),
                ("uid", s.user_id.into()),
                ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()),
            ],
        )
        .await?;
    let found: Vec<i64> = rows.iter().map(|r| r.i64(0)).collect();
    Ok(json_with(&json!({"found": found}), &[("Cache-Control", "private, no-store")]))
}
