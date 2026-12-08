//! 지도 메뉴 API (예전 api/map.py).
//!
//! - 넓은 범위: 사용자별 기본 격자(BASE_LEVEL)를 한 번 집계해 메모리에 두고(GRID_TTL 마다 뒤에서 갱신), 거친 단계는 정수 시프트로 합친다.
//! - 좁은 범위: 화면 범위만 좌표 인덱스로 읽어 묶는다. 모든 쿼리에 statement_timeout 을 건다.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::routing::get;
use axum::Router;
use chrono::{DateTime, TimeZone, Utc};
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::util::TtlCache;
use crate::db::{Arg, Db, RowExt};
use crate::util::round_to;
use crate::web::*;

pub const BASE_LEVEL: i32 = 13;
pub const MIN_LEVEL: i32 = 2;
pub const MAX_LEVEL: i32 = 19;
pub const LEVEL_OFFSET: i32 = 2;
pub const DIRECT_FROM_ZOOM: f64 = 12.0;
const CELLS_DEFAULT: i64 = 2000;
const CELLS_MAX: i64 = 4000;
const PHOTOS_DEFAULT: i64 = 120;
const PHOTOS_MAX: i64 = 300;
const GRID_TTL: f64 = 300.0;
const GRID_HARD_TTL: f64 = 3600.0;
const STATEMENT_TIMEOUT_MS: i64 = 4000;
const DAY_LEVEL: i32 = 9;
const VISITED_MAX: usize = 80000;
const DAY_ROWS_MAX: usize = 60000;
const RESP_CACHE_TTL: f64 = 15.0;
const COORD_PATH_MAX: i64 = 4000;
const HOUR: i64 = 3600;

pub fn routes() -> Router {
    Router::new()
        .route("/api/map/config", get(config))
        .route("/api/map/clusters", get(clusters))
        .route("/api/map/time-cells", get(time_cells))
        .route("/api/map/visited-cells", get(visited_cells))
        .route("/api/map/photos", get(photos))
        .route("/api/map/time-range", get(time_range))
}

fn scope() -> String {
    SCOPE_SQL.replace("a.source_key", "p.source_key")
}


/// 0.88.1: 지도 태그·앨범 거르기 (앱 "태그·앨범별 보기"). 하나만 고를 수 있다.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Filt {
    /// 내 태그 이름 (대소문자 무시)
    Tag(String),
    /// 앨범 번호와, 보는 사람이 주인인가
    Album(i64, bool),
}

impl Filt {
    fn key(f: &Option<Filt>) -> String {
        match f {
            None => String::new(),
            Some(Filt::Tag(t)) => format!("t:{t}"),
            Some(Filt::Album(a, o)) => format!("a:{a}:{o}"),
        }
    }
    fn params(&self, params: &mut Vec<(String, Arg)>) {
        match self {
            Filt::Tag(t) => params.push(("ftag".into(), t.clone().into())),
            Filt::Album(a, o) => {
                params.push(("aid".into(), (*a).into()));
                params.push(("owner".into(), (*o).into()));
            }
        }
    }
}

/// tag= 또는 album= (둘 다면 422). 앨범은 멤버가 아니면 404 (있는지 알려 주지 않는다)
async fn filt_of(ctx: &Ctx, conn: &Db, uid: i64) -> ApiResult<Option<Filt>> {
    let tag = ctx.q("tag").map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    let album = ctx.q_int_opt("album")?;
    match (tag, album) {
        (Some(_), Some(_)) => Err(ApiError::unprocessable("tag and album: choose one")),
        (Some(t), None) => {
            if t.chars().count() > 100 {
                return Err(ApiError::unprocessable("tag: too long"));
            }
            Ok(Some(Filt::Tag(t)))
        }
        (None, Some(a)) => match super::albums::role_of(conn, a, uid).await? {
            Some(role) => Ok(Some(Filt::Album(a, role == "owner"))),
            None => Err(ApiError::not_found()),
        },
        (None, None) => Ok(None),
    }
}

/// 보이는 지도 점. 거르기가 없으면 예전과 같다. 태그는 내 폴더 권한 + 내 태그, 앨범은 albums::map_ids_sql 의 규칙(폴더 권한 대신).
fn from_sql(f: Option<&Filt>, with_scope: bool) -> String {
    let sc = if with_scope { scope() } else { String::new() };
    match f {
        Some(Filt::Album(..)) => format!(" FROM map_points p WHERE p.asset_id IN {} {sc} ", super::albums::map_ids_sql()),
        _ => {
            let tag = if matches!(f, Some(Filt::Tag(_))) {
                " AND p.asset_id IN (SELECT ft.asset_id FROM asset_tags ft JOIN tags t ON t.id = ft.tag_id WHERE t.user_id = %(uid)s AND lower(t.name) = %(ftag)s)"
            } else {
                ""
            };
            format!(
                " FROM map_points p \
                 JOIN user_folder_access u ON u.folder_id = p.folder_id AND u.user_id = %(uid)s AND u.allowed \
                      AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
                 WHERE true {sc}{tag} "
            )
        }
    }
}

const TIME_SQL: &str = " AND p.t >= %(tf)s AND p.t < %(tt)s";
fn base_grid_sql(f: Option<&Filt>) -> String {
    format!(
        "SELECT floor(p.lat / %(f)s)::int, floor(p.lon / %(f)s)::int, floor(extract(epoch FROM p.t) / 3600)::int, p.source_key, \
         count(*)::int, sum(p.lat), sum(p.lon) {} GROUP BY 1, 2, 3, 4",
        from_sql(f, false)
    )
}

pub fn cell_deg(level: i32) -> f64 {
    90.0 / 2f64.powi(level)
}

pub fn level_for_zoom(zoom: f64) -> i32 {
    ((zoom.floor() as i32) + LEVEL_OFFSET).clamp(MIN_LEVEL, MAX_LEVEL)
}

fn wrap(lon: f64) -> f64 {
    let x = (lon + 180.0).rem_euclid(360.0) - 180.0;
    if x == -180.0 && lon > 0.0 {
        180.0
    } else {
        x
    }
}

pub fn lon_spans(west: f64, east: f64) -> Vec<(f64, f64)> {
    if east - west >= 360.0 {
        return vec![(-180.0, 180.0)];
    }
    let (w, e) = (wrap(west), wrap(east));
    if w <= e {
        vec![(w, e)]
    } else {
        vec![(w, 180.0), (-180.0, e)]
    }
}

#[derive(Clone)]
pub struct Bounds {
    pub s: f64,
    pub n: f64,
    pub spans: Vec<(f64, f64)>,
}

pub fn bounds(west: f64, south: f64, east: f64, north: f64) -> ApiResult<Bounds> {
    if south > north {
        return Err(ApiError::new(422, "south must be <= north"));
    }
    if east < west {
        return Err(ApiError::new(422, "east must be >= west (use values beyond ±180 when crossing the antimeridian)"));
    }
    Ok(Bounds { s: south, n: north, spans: lon_spans(west, east) })
}

fn lon_sql(spans: &[(f64, f64)], params: &mut Vec<(String, Arg)>) -> String {
    let mut parts = Vec::new();
    for (i, (w, e)) in spans.iter().enumerate() {
        params.push((format!("w{i}"), (*w).into()));
        params.push((format!("e{i}"), (*e).into()));
        parts.push(format!("p.lon BETWEEN %(w{i})s AND %(e{i})s"));
    }
    format!("({})", parts.join(" OR "))
}

fn iso_z(t: &DateTime<Utc>) -> String {
    crate::util::py_isoformat(t).replace("+00:00", "Z")
}

static RESP: LazyLock<TtlCache<String, Arc<J>>> = LazyLock::new(|| TtlCache::new(512));

// ---------------------------------------------------------------- 격자

pub type Cell = (i32, i32, i64, f64, f64);

#[derive(Default)]
struct Hours {
    hs: Vec<i32>,
    gy: Vec<i32>,
    gx: Vec<i32>,
    n: Vec<i64>,
    sl: Vec<f64>,
    so: Vec<f64>,
}

type Years = Arc<(HashMap<(i32, i32), i64>, BTreeMap<i32, i64>, HashMap<(i32, i32), Vec<i64>>)>;

pub struct Grid {
    pub built: Instant,
    base: Arc<Base>,
    levels: Mutex<HashMap<i32, Arc<Vec<Cell>>>>,
    hours: Option<Hours>,
    months: Mutex<HashMap<String, Arc<Vec<J>>>>,
    dayc: Mutex<Option<Arc<J>>>,
    first: Mutex<HashMap<i32, Arc<HashMap<(i32, i32), i64>>>>,
    years: Mutex<HashMap<i32, Years>>,
    win: Mutex<Vec<((i32, i32, i32), Arc<Vec<Cell>>)>>,
}

fn add_into(acc: &mut Vec<Cell>, idx: &mut HashMap<(i32, i32), usize>, k: (i32, i32), n: i64, sl: f64, so: f64) {
    match idx.get(&k) {
        Some(&i) => {
            acc[i].2 += n;
            acc[i].3 += sl;
            acc[i].4 += so;
        }
        None => {
            idx.insert(k, acc.len());
            acc.push((k.0, k.1, n, sl, so));
        }
    }
}

impl Grid {
    fn new(cells: Vec<Cell>, base: Arc<Base>, mut hrows: Vec<(i32, i32, i32, i64, f64, f64)>) -> Grid {
        let hours = if hrows.is_empty() {
            None
        } else {
            hrows.sort_by_key(|r| r.2);
            let mut h = Hours::default();
            for r in hrows {
                h.hs.push(r.2);
                h.gy.push(r.0);
                h.gx.push(r.1);
                h.n.push(r.3);
                h.sl.push(r.4);
                h.so.push(r.5);
            }
            Some(h)
        };
        let mut levels = HashMap::new();
        levels.insert(BASE_LEVEL, Arc::new(cells));
        Grid {
            built: base.built,
            base,
            levels: Mutex::new(levels),
            hours,
            months: Mutex::new(HashMap::new()),
            dayc: Mutex::new(None),
            first: Mutex::new(HashMap::new()),
            years: Mutex::new(HashMap::new()),
            win: Mutex::new(Vec::new()),
        }
    }

    pub fn window(&self, lv: i32, h0: i64, h1: i64) -> Arc<Vec<Cell>> {
        let lv = lv.min(BASE_LEVEL);
        let key = (lv, h0 as i32, h1 as i32);
        if let Some(hit) = self.win.lock().unwrap().iter().find(|(k, _)| *k == key) {
            return hit.1.clone();
        }
        let mut acc = Vec::new();
        let mut idx = HashMap::new();
        if let Some(h) = &self.hours {
            let k = BASE_LEVEL - lv;
            let a = h.hs.partition_point(|x| (*x as i64) < h0);
            let b = h.hs.partition_point(|x| (*x as i64) < h1);
            for i in a..b {
                add_into(&mut acc, &mut idx, (h.gy[i] >> k, h.gx[i] >> k), h.n[i], h.sl[i], h.so[i]);
            }
        }
        let out = Arc::new(acc);
        let mut w = self.win.lock().unwrap();
        w.push((key, out.clone()));
        while w.len() > 24 {
            w.remove(0);
        }
        out
    }

    pub fn day_cells(&self) -> Arc<J> {
        if let Some(d) = self.dayc.lock().unwrap().clone() {
            return d;
        }
        let mut out = json!({"level": 0, "cells": [], "rows": []});
        if let Some(h) = self.hours.as_ref().filter(|h| !h.hs.is_empty()) {
            let mut lv = DAY_LEVEL;
            let (mut rows, mut cell, mut cidx);
            loop {
                let k = BASE_LEVEL - lv;
                rows = HashMap::<(i32, i32, i32), i64>::new();
                cell = Vec::<Cell>::new();
                cidx = HashMap::new();
                for i in 0..h.hs.len() {
                    let ck = (h.gy[i] >> k, h.gx[i] >> k);
                    let rk = (h.hs[i].div_euclid(24), ck.0, ck.1);
                    *rows.entry(rk).or_default() += h.n[i];
                    add_into(&mut cell, &mut cidx, ck, h.n[i], h.sl[i], h.so[i]);
                }
                if rows.len() <= DAY_ROWS_MAX || lv == MIN_LEVEL {
                    break;
                }
                lv -= 1;
            }
            let cells: Vec<J> = cell.iter().map(|c| json!([round_to(c.3 / c.2 as f64, 4), round_to(c.4 / c.2 as f64, 4)])).collect();
            let mut rv: Vec<(i32, usize, i64)> = rows.iter().map(|((d, y, x), c)| (*d, cidx[&(*y, *x)], *c)).collect();
            rv.sort();
            out = json!({"level": lv, "cells": cells, "rows": rv.iter().map(|r| json!([r.0, r.1, r.2])).collect::<Vec<_>>()});
        }
        let out = Arc::new(out);
        *self.dayc.lock().unwrap() = Some(out.clone());
        out
    }

    pub fn first_seen(&self, lv: i32) -> Arc<HashMap<(i32, i32), i64>> {
        if let Some(f) = self.first.lock().unwrap().get(&lv) {
            return f.clone();
        }
        let mut out = HashMap::new();
        if let Some(h) = &self.hours {
            let k = BASE_LEVEL - lv;
            for i in 0..h.hs.len() {
                out.entry((h.gy[i] >> k, h.gx[i] >> k)).or_insert(h.hs[i] as i64 * HOUR);
            }
        }
        let out = Arc::new(out);
        self.first.lock().unwrap().insert(lv, out.clone());
        out
    }

    pub fn years(&self, lv: i32) -> Years {
        if let Some(y) = self.years.lock().unwrap().get(&lv) {
            return y.clone();
        }
        let mut bits: HashMap<(i32, i32), i64> = HashMap::new();
        let mut counts: BTreeMap<i32, i64> = BTreeMap::new();
        let mut per: Vec<(((i32, i32), i32), i64)> = Vec::new();
        let mut per_idx: HashMap<((i32, i32), i32), usize> = HashMap::new();
        if let Some(h) = &self.hours {
            let k = BASE_LEVEL - lv;
            let starts: Vec<i64> = (2000..2032).map(|y| Utc.with_ymd_and_hms(y, 1, 1, 0, 0, 0).unwrap().timestamp().div_euclid(86400)).collect();
            let mut memo: HashMap<i64, i32> = HashMap::new();
            for i in 0..h.hs.len() {
                let day = (h.hs[i] as i64).div_euclid(24);
                let y = *memo.entry(day).or_insert_with(|| (starts.partition_point(|s| *s <= day) as i32 - 1).max(0));
                let key = (h.gy[i] >> k, h.gx[i] >> k);
                *bits.entry(key).or_default() |= 1i64 << y.min(30);
                *counts.entry(2000 + y).or_default() += h.n[i];
                let pk = (key, y.min(30));
                match per_idx.get(&pk) {
                    Some(&j) => per[j].1 += h.n[i],
                    None => {
                        per_idx.insert(pk, per.len());
                        per.push((pk, h.n[i]));
                    }
                }
            }
        }
        let mut multi: HashMap<(i32, i32), Vec<i64>> = HashMap::new();
        for ((key, yi), c) in &per {
            let b = bits[key];
            if b & (b - 1) != 0 {
                let e = multi.entry(*key).or_default();
                e.push(*yi as i64);
                e.push(*c);
            }
        }
        let out: Years = Arc::new((bits, counts, multi));
        self.years.lock().unwrap().insert(lv, out.clone());
        out
    }

    pub fn months(&self, tz: &str) -> Arc<Vec<J>> {
        if let Some(m) = self.months.lock().unwrap().get(tz) {
            return m.clone();
        }
        let Some(h) = &self.hours else { return Arc::new(vec![]) };
        let zone: chrono_tz::Tz = tz.parse().unwrap_or(chrono_tz::UTC);
        let mut acc: BTreeMap<String, i64> = BTreeMap::new();
        let mut memo: HashMap<i64, String> = HashMap::new();
        for i in 0..h.hs.len() {
            let hh = h.hs[i] as i64;
            let key = memo
                .entry(hh.div_euclid(24))
                .or_insert_with(|| zone.timestamp_opt(hh * HOUR, 0).single().map(|t| t.format("%Y-%m").to_string()).unwrap_or_default())
                .clone();
            *acc.entry(key).or_default() += h.n[i];
        }
        let out = Arc::new(acc.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>());
        self.months.lock().unwrap().insert(tz.to_string(), out.clone());
        out
    }

    pub fn span(&self) -> Option<(i64, i64)> {
        let h = self.hours.as_ref().filter(|h| !h.hs.is_empty())?;
        Some((h.hs[0] as i64 * HOUR, (*h.hs.last().unwrap() as i64 + 1) * HOUR))
    }

    pub fn level(&self, lv: i32) -> Arc<Vec<Cell>> {
        let lv = lv.min(BASE_LEVEL);
        let mut g = self.levels.lock().unwrap();
        if let Some(c) = g.get(&lv) {
            return c.clone();
        }
        let k = BASE_LEVEL - lv;
        let base = g[&BASE_LEVEL].clone();
        let mut acc = Vec::new();
        let mut idx = HashMap::new();
        for &(gy, gx, n, sl, so) in base.iter() {
            add_into(&mut acc, &mut idx, (gy >> k, gx >> k), n, sl, so);
        }
        let out = Arc::new(acc);
        g.insert(lv, out.clone());
        out
    }
}

pub struct Base {
    rows: Vec<(i32, i32, i32, String, i64, f64, f64)>,
    built: Instant,
}

struct Store {
    bases: HashMap<i64, Arc<Base>>,
    locks: HashMap<i64, Arc<tokio::sync::Mutex<()>>>,
    refreshing: std::collections::HashSet<i64>,
    grids: HashMap<(i64, Option<Vec<String>>), Arc<Grid>>,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    Mutex::new(Store { bases: HashMap::new(), locks: HashMap::new(), refreshing: Default::default(), grids: HashMap::new() })
});

async fn load_base(conn: &mut Db, uid: i64, stale: f64, f: Option<&Filt>) -> anyhow::Result<Arc<Base>> {
    let t0 = Instant::now();
    let sql = base_grid_sql(f);
    let mut params: Vec<(String, Arg)> = vec![("f".into(), cell_deg(BASE_LEVEL).into()), ("uid".into(), uid.into()), ("stale".into(), stale.into())];
    if let Some(f) = f {
        f.params(&mut params);
    }
    let rows = crate::tx!(conn, {
        conn.batch(&format!("SET LOCAL statement_timeout = {}", STATEMENT_TIMEOUT_MS * 3)).await?;
        conn.batch("SET LOCAL max_parallel_workers_per_gather = 0").await?;
        Ok(conn.qn(&sql, params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()).await?)
    })?;
    let rows: Vec<_> = rows.iter().map(|r| (r.i64(0) as i32, r.i64(1) as i32, r.i64(2) as i32, r.s(3), r.i64(4), r.f64(5), r.f64(6))).collect();
    tracing::info!("map base built: user={uid} rows={} in {:.0}ms", rows.len(), t0.elapsed().as_secs_f64() * 1000.0);
    Ok(Arc::new(Base { rows, built: Instant::now() }))
}

fn grid_from(base: Arc<Base>, skeys: &Option<Vec<String>>) -> Grid {
    let mut acc = Vec::new();
    let mut idx = HashMap::new();
    let mut hacc: Vec<(i32, i32, i32, i64, f64, f64)> = Vec::new();
    let mut hidx: HashMap<(i32, i32, i32), usize> = HashMap::new();
    for (gy, gx, h, src, n, sl, so) in &base.rows {
        if let Some(k) = skeys {
            if !k.contains(src) {
                continue;
            }
        }
        add_into(&mut acc, &mut idx, (*gy, *gx), *n, *sl, *so);
        match hidx.get(&(*gy, *gx, *h)) {
            Some(&i) => {
                hacc[i].3 += n;
                hacc[i].4 += sl;
                hacc[i].5 += so;
            }
            None => {
                hidx.insert((*gy, *gx, *h), hacc.len());
                hacc.push((*gy, *gx, *h, *n, *sl, *so));
            }
        }
    }
    Grid::new(acc, base.clone(), hacc)
}

async fn get_base(pool: &deadpool_postgres::Pool, conn: &mut Db, uid: i64, stale: f64) -> anyhow::Result<Arc<Base>> {
    let (g, lock) = {
        let mut s = STORE.lock().unwrap();
        let lock = s.locks.entry(uid).or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))).clone();
        (s.bases.get(&uid).cloned(), lock)
    };
    // 권한 판정이 바뀐 뒤에 만든 것만 쓴다 (그 전 것은 0장일 수 있다)
    let g = g.filter(|g| g.built.elapsed().as_secs_f64() <= crate::authz::since_access_change());
    if let Some(g) = &g {
        let age = g.built.elapsed().as_secs_f64();
        if age < GRID_TTL {
            return Ok(g.clone());
        }
        if age < GRID_HARD_TTL {
            let start = STORE.lock().unwrap().refreshing.insert(uid);
            if start {
                let pool = pool.clone();
                let lock = lock.clone();
                tokio::spawn(async move {
                    let r: anyhow::Result<()> = async {
                        let _g = lock.lock().await;
                        let mut conn = crate::db::get(&pool).await?;
                        let b = load_base(&mut conn, uid, stale, None).await?;
                        STORE.lock().unwrap().bases.insert(uid, b);
                        Ok(())
                    }
                    .await;
                    if let Err(e) = r {
                        tracing::warn!("map grid refresh failed ({e})");
                    }
                    STORE.lock().unwrap().refreshing.remove(&uid);
                });
            }
            return Ok(g.clone());
        }
    }
    let _g = lock.lock().await;
    if let Some(g) = STORE.lock().unwrap().bases.get(&uid).cloned() {
        if g.built.elapsed().as_secs_f64() < crate::authz::cache_ttl(GRID_TTL) {
            return Ok(g);
        }
    }
    let b = load_base(conn, uid, stale, None).await?;
    STORE.lock().unwrap().bases.insert(uid, b.clone());
    Ok(b)
}

pub async fn get_grid(pool: &deadpool_postgres::Pool, conn: &mut Db, uid: i64, stale: f64, skeys: Option<Vec<String>>) -> anyhow::Result<Arc<Grid>> {
    let base = get_base(pool, conn, uid, stale).await?;
    let key = (uid, skeys.clone());
    if let Some(g) = STORE.lock().unwrap().grids.get(&key) {
        if Arc::ptr_eq(&g.base, &base) {
            return Ok(g.clone());
        }
    }
    let g = Arc::new(grid_from(base, &skeys));
    STORE.lock().unwrap().grids.insert(key, g.clone());
    Ok(g)
}

/// 0.88.1: 거른 지도의 격자. 고를 때마다 다시 세지 않게 잠깐(GRID_TTL) 둔다. 계정·거르기·보기 범위마다 하나
static FGRIDS: LazyLock<Mutex<HashMap<(i64, String, Option<Vec<String>>), Arc<Grid>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

async fn grid_for(pool: &deadpool_postgres::Pool, conn: &mut Db, uid: i64, stale: f64, skeys: Option<Vec<String>>, f: &Option<Filt>) -> anyhow::Result<Arc<Grid>> {
    let Some(fl) = f else { return get_grid(pool, conn, uid, stale, skeys).await };
    let key = (uid, Filt::key(f), skeys.clone());
    if let Some(g) = FGRIDS.lock().unwrap().get(&key) {
        let age = g.built.elapsed().as_secs_f64();
        if age < crate::authz::cache_ttl(GRID_TTL) && age <= crate::authz::since_access_change() {
            return Ok(g.clone());
        }
    }
    let base = load_base(conn, uid, stale, Some(fl)).await?;
    let g = Arc::new(grid_from(base, &skeys));
    let mut m = FGRIDS.lock().unwrap();
    if m.len() >= 64 {
        m.clear();
    }
    m.insert(key, g.clone());
    Ok(g)
}

pub fn reset_grids() {
    FGRIDS.lock().unwrap().clear();
    {
        let mut s = STORE.lock().unwrap();
        s.bases.clear();
        s.grids.clear();
        s.refreshing.clear();
    }
    RESP.clear();
}

fn estimate(g: &Grid, b: &Bounds) -> i64 {
    let width: f64 = b.spans.iter().map(|(w, e)| e - w).sum();
    let width = if width == 0.0 { 1e-9 } else { width };
    let lv = ((90.0 * 32.0 / width).log2().floor() as i32).clamp(MIN_LEVEL, BASE_LEVEL);
    let (cells, _) = select_cells(&g.level(lv), lv, b, usize::MAX);
    cells.iter().map(|c| c[2].as_i64().unwrap_or(0)).sum()
}

fn select_cells(cells: &[Cell], lv: i32, b: &Bounds, limit: usize) -> (Vec<J>, bool) {
    let f = cell_deg(lv);
    let (gy0, gy1) = ((b.s / f).floor() as i64, (b.n / f).floor() as i64);
    let xr: Vec<(i64, i64)> = b.spans.iter().map(|(w, e)| ((w / f).floor() as i64, (e / f).floor() as i64)).collect();
    let mut out: Vec<(i64, f64, f64)> = Vec::new();
    for &(gy, gx, n, sl, so) in cells {
        let (gy, gx) = (gy as i64, gx as i64);
        if gy < gy0 || gy > gy1 {
            continue;
        }
        if !xr.iter().any(|(x0, x1)| *x0 <= gx && gx <= *x1) {
            continue;
        }
        out.push((n, sl, so));
    }
    let truncated = out.len() > limit;
    if truncated {
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out.truncate(limit);
    }
    (out.iter().map(|(n, sl, so)| json!([round_to(sl / *n as f64, 5), round_to(so / *n as f64, 5), n])).collect(), truncated)
}

static RUN_GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);

fn busy(retry: &str) -> ApiError {
    ApiError::new(503, "busy").header("Retry-After", retry)
}

async fn run(conn: &mut Db, sql: &str, params: Vec<(String, Arg)>, prefer_order: bool) -> ApiResult<Vec<tokio_postgres::Row>> {
    let permit = match tokio::time::timeout(Duration::from_secs(4), RUN_GATE.acquire()).await {
        Ok(Ok(p)) => p,
        _ => {
            tracing::warn!("map query waited > 4s for a slot");
            return Err(busy("2"));
        }
    };
    let r: anyhow::Result<Vec<tokio_postgres::Row>> = crate::tx!(conn, {
        if prefer_order {
            conn.batch("SET LOCAL enable_bitmapscan = off").await?;
        }
        conn.batch(&format!("SET LOCAL statement_timeout = {STATEMENT_TIMEOUT_MS}")).await?;
        conn.batch("SET LOCAL plan_cache_mode = force_custom_plan").await?;
        Ok(conn.qn(sql, params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect()).await?)
    });
    drop(permit);
    match r {
        Ok(v) => Ok(v),
        Err(e) if crate::db::is_query_canceled(&e) => {
            tracing::warn!("map query timed out (> {STATEMENT_TIMEOUT_MS}ms)");
            Err(busy("2"))
        }
        Err(e) => Err(e.into()),
    }
}

fn time_window(ctx: &Ctx) -> ApiResult<Option<(DateTime<Utc>, DateTime<Utc>)>> {
    let (f, t) = (ctx.q_dt("t_from")?, ctx.q_dt("t_to")?);
    match (f, t) {
        (Some(f), Some(t)) => {
            if t <= f {
                return Err(ApiError::new(422, "bad time window"));
            }
            Ok(Some((f, t)))
        }
        _ => Ok(None),
    }
}

fn fkey(parts: &[f64]) -> String {
    parts.iter().map(|p| format!("{}", round_to(*p, 6))).collect::<Vec<_>>().join(",")
}

async fn session_of(ctx: &Ctx) -> ApiResult<crate::sessions::AppSession> {
    let conn = ctx.db().await?;
    ctx.require_session(&conn).await
}

async fn config(ctx: Ctx) -> ApiResult {
    session_of(&ctx).await?;
    let s = &ctx.st.settings;
    let opt = |v: &str| if v.is_empty() { J::Null } else { J::String(v.to_string()) };
    Ok(json_with(
        &json!({
            "tiles": opt(&s.map_tiles_url), "glyphs": opt(&s.map_glyphs_url), "attribution": s.map_attribution,
            "direct_from_zoom": DIRECT_FROM_ZOOM as i64, "level_offset": LEVEL_OFFSET, "max_level": MAX_LEVEL,
        }),
        &[("Cache-Control", "private, max-age=300")],
    ))
}

fn bounds_q(ctx: &Ctx) -> ApiResult<Bounds> {
    let west = ctx.q_float_req("west", -540.0, 540.0)?;
    let south = ctx.q_float_req("south", -90.0, 90.0)?;
    let east = ctx.q_float_req("east", -540.0, 540.0)?;
    let north = ctx.q_float_req("north", -90.0, 90.0)?;
    bounds(west, south, east, north)
}

async fn clusters(ctx: Ctx) -> ApiResult {
    let b = bounds_q(&ctx)?;
    let zoom = ctx.q_float_req("zoom", 0.0, 24.0)?;
    let limit = ctx.q_int_range("limit", CELLS_DEFAULT, 1, CELLS_MAX)?;
    let lv = level_for_zoom(zoom);
    let t0 = Instant::now();
    let mut conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let stale = ctx.st.settings.authz_list_max_stale_seconds;
    let skeys = ctx.scope_keys();
    let tw = time_window(&ctx)?;
    let filt = filt_of(&ctx, &conn, session.user_id).await?;
    let (cells, truncated, source);
    if zoom < DIRECT_FROM_ZOOM {
        let g = grid_for(&ctx.st.pool, &mut conn, session.user_id, stale, skeys, &filt).await?;
        let src = match tw {
            None => g.level(lv),
            Some((tf, tt)) => g.window(lv, (tf.timestamp() as f64 / HOUR as f64).floor() as i64, ((tt.timestamp_micros() as f64 / 1e6) / HOUR as f64).ceil() as i64),
        };
        let r = select_cells(&src, lv, &b, limit as usize);
        cells = r.0;
        truncated = r.1;
        source = "grid";
    } else {
        let mut spans = Vec::new();
        for (w, e) in &b.spans {
            spans.push(*w);
            spans.push(*e);
        }
        let key = format!(
            "c|{}|{}|{}|{:?}|{}|{}|{}|{limit}",
            session.user_id,
            Filt::key(&filt),
            skeys.as_ref().map(|k| k.join(",")).unwrap_or_else(|| "all".into()),
            tw.map(|(a, b)| (a.timestamp_micros(), b.timestamp_micros())),
            lv,
            fkey(&[b.s, b.n]),
            fkey(&spans)
        );
        let hit = match RESP.get(&key, crate::authz::cache_ttl(RESP_CACHE_TTL)) {
            Some(h) => h,
            None => {
                let mut params: Vec<(String, Arg)> = vec![
                    ("uid".into(), session.user_id.into()),
                    ("stale".into(), stale.into()),
                    ("skeys".into(), skeys.clone().into()),
                    ("f".into(), cell_deg(lv).into()),
                    ("s".into(), b.s.into()),
                    ("n".into(), b.n.into()),
                    ("lim".into(), (limit + 1).into()),
                ];
                if let Some(f) = &filt {
                    f.params(&mut params);
                }
                if let Some((tf, tt)) = tw {
                    params.push(("tf".into(), tf.into()));
                    params.push(("tt".into(), tt.into()));
                }
                let lon = lon_sql(&b.spans, &mut params);
                let sql = format!(
                    "SELECT count(*)::int, avg(p.lat), avg(p.lon) {}{} AND p.lat BETWEEN %(s)s AND %(n)s AND {lon} \
                     GROUP BY floor(p.lat / %(f)s), floor(p.lon / %(f)s) ORDER BY 1 DESC LIMIT %(lim)s",
                    from_sql(filt.as_ref(), true),
                    if tw.is_some() { TIME_SQL } else { "" }
                );
                let rows = run(&mut conn, &sql, params, false).await?;
                let cs: Vec<J> = rows.iter().take(limit as usize).map(|r| json!([round_to(r.f64(1), 6), round_to(r.f64(2), 6), r.i64(0)])).collect();
                let h = Arc::new(json!([cs, rows.len() > limit as usize]));
                RESP.put(key, h.clone());
                h
            }
        };
        cells = hit[0].as_array().cloned().unwrap_or_default();
        truncated = hit[1].as_bool().unwrap_or(false);
        source = "direct";
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if ms > 500.0 {
        tracing::warn!("slow map clusters: {ms:.0}ms level={lv} source={source} cells={}", cells.len());
    }
    Ok(json_with(
        &json!({"level": lv, "cell_deg": cell_deg(lv), "fields": ["latitude", "longitude", "photo_count"], "cells": cells, "truncated": truncated, "source": source}),
        &[("Cache-Control", "private, no-store"), ("Server-Timing", &format!("db;dur={ms:.1}"))],
    ))
}

async fn time_cells(ctx: Ctx) -> ApiResult {
    let mut conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let filt = filt_of(&ctx, &conn, session.user_id).await?;
    let g = grid_for(&ctx.st.pool, &mut conn, session.user_id, ctx.st.settings.authz_list_max_stale_seconds, ctx.scope_keys(), &filt).await?;
    drop(conn);
    let d = tokio::task::spawn_blocking(move || g.day_cells()).await.map_err(|e| ApiError::from(anyhow::anyhow!(e)))?;
    Ok(json_with(
        &json!({"level": d["level"], "day_seconds": 86400, "fields": ["day", "cell", "photo_count"], "cells": d["cells"], "rows": d["rows"]}),
        &[("Cache-Control", "private, no-store")],
    ))
}

async fn visited_cells(ctx: Ctx) -> ApiResult {
    let mut conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let g = get_grid(&ctx.st.pool, &mut conn, session.user_id, ctx.st.settings.authz_list_max_stale_seconds, ctx.scope_keys()).await?;
    drop(conn);
    let body = tokio::task::spawn_blocking(move || {
        let mut lv = BASE_LEVEL;
        let mut cells = g.level(lv);
        while cells.len() > VISITED_MAX && lv > MIN_LEVEL {
            lv -= 1;
            cells = g.level(lv);
        }
        let first = g.first_seen(lv);
        let years = g.years(lv);
        let (ybits, ycount, ymulti) = (&years.0, &years.1, &years.2);
        let ys: serde_json::Map<String, J> = ycount.iter().map(|(y, n)| (y.to_string(), json!(n))).collect();
        let cs: Vec<J> = cells
            .iter()
            .map(|c| {
                let k = (c.0, c.1);
                json!([
                    round_to(c.3 / c.2 as f64, 4),
                    round_to(c.4 / c.2 as f64, 4),
                    c.2,
                    first.get(&k).copied().unwrap_or(0),
                    ybits.get(&k).copied().unwrap_or(0),
                    ymulti.get(&k).map(|v| json!(v)).unwrap_or(J::Null)
                ])
            })
            .collect();
        json!({"level": lv, "fields": ["latitude", "longitude", "photo_count", "first_seen", "year_bits", "year_counts"], "years": ys, "cells": cs})
    })
    .await
    .map_err(|e| ApiError::from(anyhow::anyhow!(e)))?;
    Ok(json_with(&body, &[("Cache-Control", "private, no-store")]))
}

const DETAIL_SQL: &str = "SELECT a.id, a.media_type, a.width, a.height, a.effective_time, to_hex(hashtext(a.file_size::text || ':' || a.mtime_ns::text)), \
       m.duration_seconds, a.motion_status, a.motion_source, a.motion_asset_id, a.placeholder \
FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE a.id = ANY(%(ids)s)";
const MOTION_ALIVE_SQL: &str = "SELECT id FROM assets WHERE id = ANY(%(ids)s) AND status IN ('active', 'processing')";

async fn photos(ctx: Ctx) -> ApiResult {
    let b = bounds_q(&ctx)?;
    if let Some(z) = ctx.q_float_opt("zoom")? {
        if !(0.0..=24.0).contains(&z) {
            return Err(ApiError::unprocessable("zoom: out of range"));
        }
    }
    let limit = ctx.q_int_range("limit", PHOTOS_DEFAULT, 1, PHOTOS_MAX)?;
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|c| c.chars().count() > 200).unwrap_or(false) {
        return Err(ApiError::unprocessable("cursor: too long"));
    }
    let after = match &cursor {
        Some(c) => Some(super::timeline::decode_cursor(c)?),
        None => None,
    };
    let t0 = Instant::now();
    let mut conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let skeys = ctx.scope_keys();
    let tw = time_window(&ctx)?;
    let filt = filt_of(&ctx, &conn, session.user_id).await?;
    let mut spans = Vec::new();
    for (w, e) in &b.spans {
        spans.push(*w);
        spans.push(*e);
    }
    let key = format!(
        "p|{}|{}|{}|{:?}|{}|{}|{limit}|{}",
        session.user_id,
        Filt::key(&filt),
        skeys.as_ref().map(|k| k.join(",")).unwrap_or_else(|| "all".into()),
        tw.map(|(a, b)| (a.timestamp_micros(), b.timestamp_micros())),
        fkey(&[b.s, b.n]),
        fkey(&spans),
        cursor.clone().unwrap_or_default()
    );
    let rows = match RESP.get(&key, crate::authz::cache_ttl(RESP_CACHE_TTL)) {
        Some(h) => h,
        None => {
            let stale = ctx.st.settings.authz_list_max_stale_seconds;
            let mut params: Vec<(String, Arg)> = vec![
                ("uid".into(), session.user_id.into()),
                ("stale".into(), stale.into()),
                ("s".into(), b.s.into()),
                ("n".into(), b.n.into()),
                ("lim".into(), (limit + 1).into()),
                ("skeys".into(), skeys.clone().into()),
            ];
            if let Some(f) = &filt {
                f.params(&mut params);
            }
            let est = if tw.is_some() {
                COORD_PATH_MAX + 1
            } else {
                let g = grid_for(&ctx.st.pool, &mut conn, session.user_id, stale, skeys.clone(), &filt).await?;
                estimate(&g, &b)
            };
            let lon = lon_sql(&b.spans, &mut params);
            let mut wh = format!(" AND p.lat BETWEEN %(s)s AND %(n)s AND {lon}");
            if let Some((tf, tt)) = tw {
                wh.push_str(TIME_SQL);
                params.push(("tf".into(), tf.into()));
                params.push(("tt".into(), tt.into()));
            }
            if let Some((at, aid)) = after {
                wh.push_str(" AND (p.t, p.asset_id) < (%(at)s, %(caid)s)");
                params.push(("at".into(), at.into()));
                params.push(("caid".into(), aid.into()));
            }
            let order = " ORDER BY p.t DESC, p.asset_id DESC LIMIT %(lim)s";
            let photos_sql = format!("SELECT p.asset_id, p.t, p.lat, p.lon {}", from_sql(filt.as_ref(), true));
            let prow = if est <= COORD_PATH_MAX {
                let sql = photos_sql.replacen(
                    "FROM map_points p",
                    &format!("FROM (SELECT * FROM map_points p WHERE p.lat BETWEEN %(s)s AND %(n)s AND {lon} OFFSET 0) p"),
                    1,
                ) + &wh
                    + order;
                run(&mut conn, &sql, params, false).await?
            } else {
                run(&mut conn, &(photos_sql + &wh + order), params, true).await?
            };
            let ids: Vec<Uuid> = prow.iter().map(|r| r.uuid(0)).collect();
            let det: HashMap<Uuid, tokio_postgres::Row> = if ids.is_empty() {
                HashMap::new()
            } else {
                run(&mut conn, DETAIL_SQL, vec![("ids".into(), ids.into())], false).await?.into_iter().map(|r| (r.uuid(0), r)).collect()
            };
            let mut items: Vec<(tokio_postgres::Row, f64, f64)> = Vec::new();
            let mut det = det;
            for r in &prow {
                if let Some(d) = det.remove(&r.uuid(0)) {
                    items.push((d, r.f64(2), r.f64(3)));
                }
            }
            let pair: Vec<Uuid> = items
                .iter()
                .filter(|(d, _, _)| d.os(7).as_deref() == Some("supported") && d.os(8).as_deref() != Some("embedded_range"))
                .filter_map(|(d, _, _)| d.ouuid(9))
                .collect();
            let alive: std::collections::HashSet<Uuid> = if pair.is_empty() {
                Default::default()
            } else {
                run(&mut conn, MOTION_ALIVE_SQL, vec![("ids".into(), pair.into())], false).await?.iter().map(|r| r.uuid(0)).collect()
            };
            let out: Vec<J> = items
                .iter()
                .map(|(d, lat, lon)| {
                    let kind = d.s(1);
                    let motion = d.os(7).as_deref() == Some("supported")
                        && (d.os(8).as_deref() == Some("embedded_range") || d.ouuid(9).map(|x| alive.contains(&x)).unwrap_or(false));
                    json!({
                        "id": d.uuid(0).to_string(), "type": kind, "width": d.v(2).to_json(), "height": d.v(3).to_json(),
                        "taken_at": iso_z(&d.ts(4)), "duration": if kind == "video" { d.v(6).to_json() } else { J::Null },
                        "ver": d.v(5).to_json(), "motion": motion, "placeholder": ph_url(d.obytes(10)),
                        "latitude": round_to(*lat, 6), "longitude": round_to(*lon, 6),
                        "_t": crate::util::py_isoformat(&d.ts(4)),
                    })
                })
                .collect();
            let h = Arc::new(J::Array(out));
            RESP.put(key, h.clone());
            h
        }
    };
    drop(conn);
    let all = rows.as_array().cloned().unwrap_or_default();
    let more = all.len() > limit as usize;
    let mut page: Vec<J> = all.into_iter().take(limit as usize).collect();
    let next = if more {
        let last = page.last().unwrap();
        let t = DateTime::parse_from_rfc3339(last["_t"].as_str().unwrap_or("")).map(|t| t.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now());
        let id = Uuid::parse_str(last["id"].as_str().unwrap_or("")).unwrap_or_default();
        J::String(super::timeline::encode_cursor(&t, &id))
    } else {
        J::Null
    };
    for p in page.iter_mut() {
        if let Some(o) = p.as_object_mut() {
            o.remove("_t");
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if ms > 500.0 {
        tracing::warn!("slow map photos: {ms:.0}ms n={}", page.len());
    }
    Ok(json_with(
        &json!({"items": page, "has_more": more, "next_cursor": next}),
        &[("Cache-Control", "private, no-store"), ("Server-Timing", &format!("db;dur={ms:.1}"))],
    ))
}

// ---------------------------------------------------------------- 시간 슬라이더 범위

const RANGE_TTL: f64 = 300.0;
const RANGE_WAIT: f64 = 2.5;

struct RangeEnt {
    data: Option<J>,
    at: Instant,
    run: bool,
}

static RANGE: LazyLock<Mutex<HashMap<String, RangeEnt>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

async fn compute_range(st: super::St, uid: i64, skeys: Option<Vec<String>>, tz: String, key: String) {
    let r: anyhow::Result<J> = async {
        let mut conn = crate::db::get(&st.pool).await?;
        let g = get_grid(&st.pool, &mut conn, uid, st.settings.authz_list_max_stale_seconds, skeys).await?;
        drop(conn);
        let sp = g.span();
        let months = g.months(&tz);
        let n: i64 = months.iter().map(|m| m[1].as_i64().unwrap_or(0)).sum();
        let iso = |s: i64| J::String(crate::util::py_isoformat(&crate::util::ts_from_epoch(s as f64)));
        Ok(json!({
            "min": sp.map(|s| iso(s.0)).unwrap_or(J::Null), "max": sp.map(|s| iso(s.1)).unwrap_or(J::Null),
            "count": n, "months": *months,
        }))
    }
    .await;
    let mut g = RANGE.lock().unwrap();
    if let Some(e) = g.get_mut(&key) {
        match r {
            Ok(d) => {
                e.data = Some(d);
                e.at = Instant::now();
            }
            Err(err) => tracing::warn!("map time-range failed ({err})"),
        }
        e.run = false;
    }
}

async fn time_range(ctx: Ctx) -> ApiResult {
    let session = session_of(&ctx).await?;
    let skeys = ctx.scope_keys();
    let tz = ctx.st.settings.app_timezone.clone();
    let key = format!("{}|{}|{}", session.user_id, skeys.as_ref().map(|k| k.join(",")).unwrap_or_default(), tz);
    let hdr = [("Cache-Control", "private, no-store")];
    let (data, start) = {
        let mut g = RANGE.lock().unwrap();
        let e = g.entry(key.clone()).or_insert(RangeEnt { data: None, at: Instant::now(), run: false });
        let fresh = e.data.is_some() && e.at.elapsed().as_secs_f64() < RANGE_TTL;
        let start = !fresh && !e.run;
        if start {
            e.run = true;
        }
        (e.data.clone(), start)
    };
    if start {
        tokio::spawn(compute_range(ctx.st.clone(), session.user_id, skeys, tz, key.clone()));
    }
    if let Some(d) = data {
        return Ok(json_with(&d, &hdr));
    }
    let deadline = Instant::now() + Duration::from_secs_f64(RANGE_WAIT);
    loop {
        {
            let g = RANGE.lock().unwrap();
            if let Some(e) = g.get(&key) {
                if !e.run {
                    return match &e.data {
                        Some(d) => Ok(json_with(d, &hdr)),
                        None => Err(busy("3")),
                    };
                }
            }
        }
        if Instant::now() >= deadline {
            return Ok(json_with(&json!({"pending": true}), &hdr));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
