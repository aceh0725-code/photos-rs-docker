//! 발견 > 기록 (예전 api/discover.py): 내 사진 모음에서 재미있는 기록을 골라 표지와 함께 내려 준다. 화면은 미리 계산해 둔 값만 읽는다.
//!
//! - GET /api/discover/records               : 기록 카드 목록 (discover_cache 의 값. 없으면 한 번 계산해 저장한다)
//! - GET /api/discover/records/{kind}/photos : 그 기록의 사진 묶음
//! - GET /api/discover/here                  : 지금 있는 곳이 기록을 새로 쓸 수 있는지
//!
//! 계산은 (사용자, 보기 범위)마다 한 번 하고 discover_cache 에 둔다. 낡은 값은 보여 주면서 뒤에서 다시 계산한다.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::extract::Path;
use axum::routing::get;
use axum::Router;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use chrono_tz::Tz;
use serde_json::{json, Map, Value as J};
use tokio::sync::Notify;
use tokio_postgres::Row;
use uuid::Uuid;

use super::envstats::{Scope, TERRAIN_OK, WX_OK};
use super::util::TtlCache;
use super::{folders, fresh, AppState, St};
use crate::db::{self, Arg, Db, RowExt};
use crate::records_state::VERSION;
use crate::util::{commas_f, commas_i, iso_z};
use crate::web::*;

const SCOPES: [&str; 3] = ["all", "personal", "shared"];
const MAX_AGE: f64 = 24.0 * 3600.0;
const SOFT_AGE: f64 = 15.0 * 60.0;
const MIN_REFRESH: f64 = 300.0;
const PAGE_DEFAULT: i64 = 90;
const PAGE_MAX: i64 = 200;
const QUERY_TIMEOUT_MS: i64 = 30000;

type P = Vec<(&'static str, Arg)>;

// 새 카드: 같은 seed(30분 단위)면 결과가 같으므로 다시 계산하지 않는다 (5만 장 1코어에서 요청당 약 150ms 절약)
static FRESH: LazyLock<TtlCache<String, Vec<(Map<String, J>, Uuid)>>> = LazyLock::new(|| TtlCache::new(64));
static TODAY: LazyLock<TtlCache<(i64, String, String), J>> = LazyLock::new(|| TtlCache::new(64));

// ---------------------------------------------------------------- SQL
const SUMMARY_SQL: &str = "{with_}
SELECT count(*) FILTER (WHERE v.media_type = 'image'), count(*) FILTER (WHERE v.media_type = 'video'),
       count(DISTINCT (v.t AT TIME ZONE %(tz)s)::date), min(v.t), max(v.t),
       count(*) FILTER (WHERE m.gps_latitude IS NOT NULL)
FROM {base} WHERE {where}";
const DAY_SQL: &str =
    "{with_}\nSELECT (v.t AT TIME ZONE %(tz)s)::date AS d, count(*) FROM {base} WHERE {where} GROUP BY 1 ORDER BY 2 DESC, 1 DESC LIMIT 1";
const MONTH_SQL: &str = "{with_}\nSELECT to_char(v.t AT TIME ZONE %(tz)s, 'YYYY-MM') AS ym, count(*) FROM {base} WHERE {where} GROUP BY 1 ORDER BY 2 DESC, 1 DESC LIMIT 1";
const YEAR_SQL: &str =
    "{with_}\nSELECT to_char(v.t AT TIME ZONE %(tz)s, 'YYYY') AS y, count(*) FROM {base} WHERE {where} GROUP BY 1 ORDER BY 2 DESC, 1 DESC LIMIT 1";
const STREAK_SQL: &str = "{with_}
SELECT min(d), max(d), count(*) FROM (
  SELECT d, d - (row_number() OVER (ORDER BY d))::int AS g FROM (
    SELECT DISTINCT (v.t AT TIME ZONE %(tz)s)::date AS d FROM {base} WHERE {where}) x) y
GROUP BY g ORDER BY 3 DESC, 2 DESC LIMIT 1";
const FAR_SQL: &str = "{with_}
SELECT d, sum(km), count(*) FROM (
  SELECT d, 6371 * 2 * asin(sqrt(least(1, power(sin(radians(lat - plat) / 2), 2)
         + cos(radians(plat)) * cos(radians(lat)) * power(sin(radians(lon - plon) / 2), 2)))) AS km
  FROM (SELECT (v.t AT TIME ZONE %(tz)s)::date AS d, m.gps_latitude AS lat, m.gps_longitude AS lon,
               lag(m.gps_latitude) OVER w AS plat, lag(m.gps_longitude) OVER w AS plon
        FROM {base} WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL
        WINDOW w AS (PARTITION BY (v.t AT TIME ZONE %(tz)s)::date ORDER BY v.t, v.asset_id)) s
  WHERE plat IS NOT NULL) z
GROUP BY d HAVING count(*) >= 1 ORDER BY 2 DESC, 1 DESC LIMIT 1";
const LONGDAY_SQL: &str = "{with_}
SELECT d, extract(epoch FROM (mx - mn)), n FROM (
  SELECT (v.t AT TIME ZONE %(tz)s)::date AS d, min(v.t) AS mn, max(v.t) AS mx, count(*) AS n FROM {base} WHERE {where} GROUP BY 1 HAVING count(*) >= 3) z
ORDER BY 2 DESC, 1 DESC LIMIT 1";
const PLACE_SQL: &str = "{with_}
SELECT round(m.gps_latitude::numeric, 2), round(m.gps_longitude::numeric, 2), count(*) FROM {base}
WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL GROUP BY 1, 2 ORDER BY 3 DESC LIMIT 1";
const HOME_SQL: &str = "{with_}
SELECT avg(m.gps_latitude), avg(m.gps_longitude), count(*) FROM {base}
WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL GROUP BY round(m.gps_latitude::numeric, 1), round(m.gps_longitude::numeric, 1) ORDER BY 3 DESC LIMIT 1";
const CAM_SQL: &str = "{with_}
SELECT m.camera_model, count(*) FROM {base} WHERE {where} AND m.camera_model IS NOT NULL AND m.camera_model <> '' GROUP BY 1 ORDER BY 2 DESC, 1 LIMIT 1";
const COVER_SQL: &str = "{with_}
SELECT v.asset_id FROM {base} WHERE {where} AND {cond}
ORDER BY (v.media_type = 'image') DESC, v.t DESC, v.asset_id DESC LIMIT 1";
const COUNT_SQL: &str = "{with_}\nSELECT count(*) FROM {base} WHERE {where} AND {cond}";

/// 사진이 찍힌 곳의 시계 시각
const LOCAL: &str = "(CASE WHEN m.capture_tz = 'offset' AND m.capture_tz_min IS NOT NULL THEN (v.t AT TIME ZONE 'UTC') + m.capture_tz_min * interval '1 minute' \
WHEN m.capture_tz = 'utc' AND m.gps_longitude IS NOT NULL THEN (v.t AT TIME ZONE 'UTC') + round(m.gps_longitude / 15) * interval '1 hour' \
ELSE v.t AT TIME ZONE %(tz)s END)";
const HOME_KM: &str = "(6371 * 2 * asin(sqrt(least(1, power(sin(radians(m.gps_latitude - %(hlat)s) / 2), 2) + cos(radians(%(hlat)s)) * cos(radians(m.gps_latitude)) \
* power(sin(radians(m.gps_longitude - %(hlon)s) / 2), 2)))))";

fn tod() -> String {
    format!("(extract(hour FROM {LOCAL}) * 60 + extract(minute FROM {LOCAL}))")
}

/// 값으로 줄 세우는 기록: kind -> (값 식, 값이 있다는 조건, 방향)
fn rank(kind: &str) -> Option<(String, String, &'static str)> {
    let s = |x: &str| x.to_string();
    let hour = format!("extract(hour FROM {LOCAL})");
    Some(match kind {
        "alt_exif" => (s("m.gps_altitude_m::float8"), s("m.gps_altitude_m IS NOT NULL"), "DESC"),
        "alt_terrain" => (s("el.elevation_m::float8"), s(TERRAIN_OK), "DESC"),
        "alt_low" => (s("el.elevation_m::float8"), s(TERRAIN_OK), "ASC"),
        "hottest" => (s("e.temperature_c::float8"), format!("{WX_OK} AND e.temperature_c IS NOT NULL"), "DESC"),
        "coldest" => (s("e.temperature_c::float8"), format!("{WX_OK} AND e.temperature_c IS NOT NULL"), "ASC"),
        "wettest" => (s("e.precipitation_mm::float8"), format!("{WX_OK} AND e.precipitation_mm IS NOT NULL AND e.precipitation_mm > 0"), "DESC"),
        "north" => (s("m.gps_latitude::float8"), s("m.gps_latitude IS NOT NULL"), "DESC"),
        "south" => (s("m.gps_latitude::float8"), s("m.gps_latitude IS NOT NULL"), "ASC"),
        "farthest_home" => (s(HOME_KM), s("m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL"), "DESC"),
        "longest_video" => (s("m.duration_seconds::float8"), s("v.media_type = 'video' AND m.duration_seconds IS NOT NULL"), "DESC"),
        "biggest_file" => (s("v.file_size::float8"), s("v.file_size IS NOT NULL"), "DESC"),
        "early_bird" => (format!("{}::float8", tod()), format!("{} >= 240", tod()), "ASC"),
        "night_owl" => (
            format!("({} + CASE WHEN {hour} < 4 THEN 1440 ELSE 0 END)::float8", tod()),
            format!("({hour} >= 22 OR {hour} < 4)"),
            "DESC",
        ),
        "oldest" => (s("extract(epoch FROM v.t)::float8"), s("v.media_type = 'image'"), "ASC"),
        _ => return None,
    })
}

fn clock(mins: f64) -> String {
    let m = (mins.round_ties_even() as i64).rem_euclid(1440);
    let (h, mi) = (m / 60, m % 60);
    let ap = if h < 6 {
        "새벽"
    } else if h < 12 {
        "오전"
    } else if h < 18 {
        "오후"
    } else if h < 21 {
        "저녁"
    } else {
        "밤"
    };
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{ap} {h12}시 {mi:02}분")
}

fn dur(sec: f64) -> String {
    let sec = sec.trunc() as i64;
    if sec >= 3600 {
        format!("{}시간 {}분", sec / 3600, sec % 3600 / 60)
    } else if sec >= 60 {
        format!("{}분 {}초", sec / 60, sec % 60)
    } else {
        format!("{sec}초")
    }
}

fn size(n: f64) -> String {
    if n >= 1e9 {
        format!("{:.2}GB", n / 1e9)
    } else {
        format!("{:.1}MB", n / 1e6)
    }
}

fn lat_txt(v: f64) -> String {
    format!("{} {:.2}°", if v >= 0.0 { "북위" } else { "남위" }, v.abs())
}

/// 값 -> 사진 칸 위의 짧은 글 / 카드의 큰 글
fn fmt(kind: &str, v: f64) -> String {
    match kind {
        "alt_exif" | "alt_terrain" | "alt_low" => format!("{}m", commas_f(v, 0)),
        "hottest" | "coldest" => format!("{v:.1}°C"),
        "wettest" => format!("{v:.1}mm"),
        "north" | "south" => lat_txt(v),
        "farthest_home" => {
            if v >= 10.0 {
                format!("{}km", commas_f(v, 0))
            } else {
                format!("{v:.1}km")
            }
        }
        "longest_video" => dur(v),
        "biggest_file" => size(v),
        "early_bird" | "night_owl" => clock(v),
        "oldest" => DateTime::from_timestamp(v.trunc() as i64, 0).map(|t| t.format("%Y.%m.%d").to_string()).unwrap_or_default(),
        _ => format!("{v}"),
    }
}

fn day_txt(d: NaiveDate) -> String {
    format!("{}년 {}월 {}일", d.year(), d.month(), d.day())
}

fn bounds_ts(d: NaiveDate, d2: NaiveDate, tz: &Tz) -> (DateTime<Utc>, DateTime<Utc>) {
    (fresh::local_midnight(d, tz).with_timezone(&Utc), fresh::local_midnight(d2 + chrono::Duration::days(1), tz).with_timezone(&Utc))
}

/// 뒤에서 계산할 때의 쿼리: 시간 제한만 넉넉히 두고 한 번에 하나씩 쓴다.
pub async fn runq(conn: &mut Db, sql: &str, params: P) -> anyhow::Result<Vec<Row>> {
    crate::tx!(conn, {
        conn.batch(&format!("SET LOCAL statement_timeout = {QUERY_TIMEOUT_MS}; SET LOCAL plan_cache_mode = force_custom_plan")).await?;
        Ok(conn.qn(sql, params).await?)
    })
}

/// 사진 묶음 g 의 표지 사진
pub async fn cover_of(conn: &mut Db, sc: &Scope, p: &P, g: &J) -> anyhow::Result<Option<Uuid>> {
    let Some((cond, extra)) = fresh::g_cond(g) else { return Ok(None) };
    let mut pp = p.clone();
    pp.extend(extra);
    let rows = runq(conn, &sc.fill(COVER_SQL).replace("{cond}", cond), pp).await?;
    Ok(rows.first().and_then(|r| r.ouuid(0)))
}

fn scope_for(st: &AppState, uid: i64, scope: &str) -> Scope {
    Scope::new(uid, st.settings.authz_list_max_stale_seconds, folders::scope_keys_of(st, Some(scope)))
}

fn base_params(st: &AppState, sc: &Scope) -> P {
    let mut p = sc.params.clone();
    p.push(("tz", st.settings.app_timezone.clone().into()));
    p
}

// 타임라인 항목과 같은 모양: 마지막 열이 라이브·모션 포토 표식
const DETAIL_SQL: &str = "
SELECT a.id, a.media_type, a.width, a.height, a.effective_time, to_hex(hashtext(a.file_size::text || ':' || a.mtime_ns::text)),
       m.duration_seconds, a.motion_status, a.motion_source, a.motion_asset_id, a.placeholder,
       (a.motion_status = 'supported' AND (a.motion_source = 'embedded_range'
            OR EXISTS (SELECT 1 FROM assets v WHERE v.id = a.motion_asset_id AND v.status IN ('active', 'processing'))))
FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE a.id = ANY(%(ids)s)";

async fn details(conn: &mut Db, ids: Vec<Uuid>) -> anyhow::Result<HashMap<Uuid, Row>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(runq(conn, DETAIL_SQL, vec![("ids", ids.into())]).await?.into_iter().map(|r| (r.uuid(0), r)).collect())
}

fn item(d: &Row) -> J {
    let ty = d.s(1);
    json!({"id": d.uuid(0).to_string(), "type": ty, "width": d.v(2).to_json(), "height": d.v(3).to_json(),
           "taken_at": d.ots(4).map(|t| J::String(iso_z(&t))).unwrap_or(J::Null),
           "duration": if ty == "video" { d.v(6).to_json() } else { J::Null }, "ver": d.v(5).to_json(),
           "motion": d.bool(11), "placeholder": ph_url(d.obytes(10))})
}

// ---------------------------------------------------------------- 계산
struct Cx<'a> {
    conn: &'a mut Db,
    sc: &'a Scope,
    p: P,
    tz: Tz,
    cards: Vec<(Map<String, J>, Option<Uuid>)>,
    leaders: Vec<Uuid>,
}

impl Cx<'_> {
    async fn run(&mut self, sql: &str) -> anyhow::Result<Vec<Row>> {
        runq(self.conn, &self.sc.fill(sql), self.p.clone()).await
    }
    async fn run_x(&mut self, sql: &str, extra: P) -> anyhow::Result<Vec<Row>> {
        let mut p = self.p.clone();
        p.extend(extra);
        runq(self.conn, &self.sc.fill(sql), p).await
    }
    async fn cover_where(&mut self, cond: &str, extra: P) -> anyhow::Result<Option<Uuid>> {
        let r = self.run_x(&COVER_SQL.replace("{cond}", cond), extra).await?;
        Ok(r.first().and_then(|r| r.ouuid(0)))
    }
    async fn count_where(&mut self, cond: &str, extra: P) -> anyhow::Result<i64> {
        let r = self.run_x(&COUNT_SQL.replace("{cond}", cond), extra).await?;
        Ok(r.first().map(|r| r.i64(0)).unwrap_or(0))
    }
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, kind: &str, title: &str, headline: String, sub: String, cover: Option<Uuid>, g: J, n: J, v: J, d: J, geo: J, asset: J) {
        let mut m = Map::new();
        for (k, x) in [
            ("kind", J::String(kind.into())),
            ("title", J::String(title.into())),
            ("headline", J::String(headline)),
            ("sub", J::String(sub)),
            ("g", g),
            ("n", n),
            ("v", v),
            ("d", d),
            ("geo", geo),
            ("asset", asset),
        ] {
            m.insert(k.into(), x);
        }
        self.cards.push((m, cover));
    }
    #[allow(clippy::too_many_arguments)]
    async fn range_card(&mut self, kind: &str, title: &str, headline: String, sub: String, d1: NaiveDate, d2: NaiveDate, n: Option<i64>, v: J) -> anyhow::Result<()> {
        let (cf, ct) = bounds_ts(d1, d2, &self.tz);
        let cond = "v.t >= %(cf)s AND v.t < %(ct)s";
        let extra: P = vec![("cf", cf.into()), ("ct", ct.into())];
        let cover = self.cover_where(cond, extra.clone()).await?;
        let n = match n {
            Some(n) => n,
            None => self.count_where(cond, extra).await?,
        };
        self.add(kind, title, headline, sub, cover, json!({"m": "range", "f": iso_z(&cf), "t": iso_z(&ct)}), J::from(n), v, J::String(d1.to_string()), J::Null, J::Null);
        Ok(())
    }
    async fn rank_card(&mut self, kind: &str, title: &str, sub: impl Fn(NaiveDate) -> String, only: Option<fn(f64) -> bool>, extra: P) -> anyhow::Result<Option<f64>> {
        let (val, ok, dirn) = rank(kind).expect("rank kind");
        let sql = format!(
            "{{with_}}\nSELECT v.asset_id, {val}, v.t, m.gps_latitude, m.gps_longitude, m.capture_tz, m.capture_tz_min FROM {{base}} WHERE {{where}} AND {ok} \
             ORDER BY 2 {dirn}, v.t {dirn}, v.asset_id {dirn} LIMIT 1"
        );
        let r = self.run_x(&sql, extra.clone()).await?;
        let Some(r) = r.first() else { return Ok(None) };
        let Some(v) = r.of64(1) else { return Ok(None) };
        if let Some(f) = only {
            if !f(v) {
                return Ok(None);
            }
        }
        let aid = r.uuid(0);
        let t = r.ts(2);
        let (la, lo) = (r.of64(3), r.of64(4));
        let (ctz, cmin) = (r.os(5), r.oi64(6));
        let n = self.run_x(&format!("{{with_}}\nSELECT count(*) FROM {{base}} WHERE {{where}} AND {ok}"), extra.clone()).await?.first().map(|r| r.i64(0)).unwrap_or(0);
        let mut loc = t.with_timezone(&self.tz).date_naive();
        if kind == "early_bird" || kind == "night_owl" {
            if ctz.as_deref() == Some("offset") && cmin.is_some() {
                loc = (t + chrono::Duration::minutes(cmin.unwrap())).date_naive();
            } else if ctz.as_deref() == Some("utc") && lo.is_some() {
                loc = (t + chrono::Duration::hours((lo.unwrap() / 15.0).round_ties_even() as i64)).date_naive();
            }
        }
        let mut g = json!({"m": "rank"});
        for (k, a) in &extra {
            if let Arg::Float(f) = a {
                match *k {
                    "hlat" => g["hl"] = json!(f),
                    "hlon" => g["ho"] = json!(f),
                    _ => {}
                }
            }
        }
        let geo = match (la, lo) {
            (Some(a), Some(b)) => json!([a, b]),
            _ => J::Null,
        };
        self.add(kind, title, fmt(kind, v), sub(loc), Some(aid), g, J::from(n), json!(v), J::String(loc.to_string()), geo, J::String(aid.to_string()));
        self.leaders.push(aid);
        Ok(Some(v))
    }
}

fn opt_f(v: Option<f64>) -> J {
    v.map(|x| json!(x)).unwrap_or(J::Null)
}

/// (payload, leader_ids, bounds). 사진 표를 훑는 무거운 일은 여기서만 한다.
pub async fn compute(conn: &mut Db, st: &AppState, uid: i64, scope: &str) -> anyhow::Result<(J, Vec<Uuid>, J)> {
    let t0 = Instant::now();
    let tz = st.settings.tz();
    let sc = scope_for(st, uid, scope);
    let p = base_params(st, &sc);
    let mut cx = Cx { conn, sc: &sc, p, tz, cards: Vec::new(), leaders: Vec::new() };
    let s = cx.run(SUMMARY_SQL).await?.into_iter().next().ok_or_else(|| anyhow::anyhow!("no summary"))?;
    let mut b = Map::new();
    let (photos, videos, with_loc) = (s.i64(0), s.i64(1), s.i64(5));
    let has = photos + videos > 0;
    if has {
        if let Some(r) = cx.run(DAY_SQL).await?.first() {
            if let Some(d) = r.odate(0) {
                let n = r.i64(1);
                cx.range_card("busiest_day", "가장 사진을 많이 찍은 날", day_txt(d), format!("{}장", commas_i(n)), d, d, Some(n), J::Null).await?;
                b.insert("day_n".into(), n.into());
                b.insert("day_d".into(), d.to_string().into());
            }
        }
        if let Some(r) = cx.run(MONTH_SQL).await?.first() {
            let (ym, n) = (r.s(0), r.i64(1));
            if let (Ok(y), Ok(mth)) = (ym[..4].parse::<i32>(), ym[5..].parse::<u32>()) {
                let d1 = NaiveDate::from_ymd_opt(y, mth, 1).unwrap();
                let d2 = NaiveDate::from_ymd_opt(if mth == 12 { y + 1 } else { y }, mth % 12 + 1, 1).unwrap() - chrono::Duration::days(1);
                cx.range_card("busiest_month", "가장 사진이 많은 달", format!("{y}년 {mth}월"), format!("{}장", commas_i(n)), d1, d2, Some(n), J::Null).await?;
                b.insert("month_n".into(), n.into());
                b.insert("month_ym".into(), ym.into());
            }
        }
        if let Some(r) = cx.run(YEAR_SQL).await?.first() {
            let (ys, n) = (r.s(0), r.i64(1));
            if n > 0 {
                if let Ok(y) = ys.parse::<i32>() {
                    let (d1, d2) = (NaiveDate::from_ymd_opt(y, 1, 1).unwrap(), NaiveDate::from_ymd_opt(y, 12, 31).unwrap());
                    cx.range_card("busiest_year", "가장 사진이 많은 해", format!("{y}년"), format!("{}장", commas_i(n)), d1, d2, Some(n), J::Null).await?;
                    b.insert("year_n".into(), n.into());
                    b.insert("year_y".into(), ys.into());
                }
            }
        }
        if let Some(r) = cx.run(STREAK_SQL).await?.first() {
            if let (Some(a), Some(b2), n) = (r.odate(0), r.odate(1), r.i64(2)) {
                if n >= 2 {
                    cx.range_card("streak", "가장 오래 이어서 찍은 기간", format!("{n}일 연속"), format!("{} ~ {}", day_txt(a), day_txt(b2)), a, b2, None, J::from(n)).await?;
                    b.insert("streak".into(), json!([a.to_string(), b2.to_string()]));
                }
            }
        }
        if let Some(r) = cx.run(LONGDAY_SQL).await?.first() {
            if let (Some(d), Some(sec)) = (r.odate(0), r.of64(1)) {
                if sec >= 3600.0 {
                    let hrs = sec / 3600.0;
                    let n = r.i64(2);
                    cx.range_card("longest_day", "가장 긴 하루", format!("{hrs:.1}시간"), format!("{} · 첫 사진부터 마지막 사진까지", day_txt(d)), d, d, Some(n), json!(hrs))
                        .await?;
                }
            }
        }
    }
    if with_loc > 1 {
        if let Some(r) = cx.run(FAR_SQL).await?.first() {
            if let (Some(d), Some(km)) = (r.odate(0), r.of64(1)) {
                if km >= 1.0 {
                    cx.range_card(
                        "farthest_day",
                        "가장 멀리 이동한 날",
                        fmt("farthest_home", km),
                        format!("{} · 사진이 찍힌 지점을 시간순으로 이은 거리", day_txt(d)),
                        d,
                        d,
                        None,
                        json!(km),
                    )
                    .await?;
                    b.insert("far_d".into(), d.to_string().into());
                }
            }
        }
        if let Some(h) = cx.run(HOME_SQL).await?.first() {
            if let (Some(a), Some(o)) = (h.of64(0), h.of64(1)) {
                b.insert("home".into(), json!([a, o]));
            }
        }
        if let Some(pl) = cx.run(PLACE_SQL).await?.first() {
            let n = pl.i64(2);
            if n >= 3 {
                let (la, lo) = (pl.f64(0), pl.f64(1));
                let cond = "m.gps_latitude >= %(la0)s AND m.gps_latitude < %(la1)s AND m.gps_longitude >= %(lo0)s AND m.gps_longitude < %(lo1)s";
                let extra: P = vec![("la0", (la - 0.005).into()), ("la1", (la + 0.005).into()), ("lo0", (lo - 0.005).into()), ("lo1", (lo + 0.005).into())];
                let cover = cx.cover_where(cond, extra).await?;
                cx.add(
                    "densest_place",
                    "가장 많이 사진을 찍은 곳",
                    format!("{}장", commas_i(n)),
                    "같은 동네(약 1km 안)에서 찍은 사진".into(),
                    cover,
                    json!({"m": "place", "la": la, "lo": lo}),
                    J::from(n),
                    J::Null,
                    J::Null,
                    json!([la, lo]),
                    J::Null,
                );
                b.insert("place_n".into(), n.into());
            }
        }
    }
    if has {
        if let Some(r) = cx.run(CAM_SQL).await?.first() {
            let (model, n) = (r.s(0), r.i64(1));
            if n >= 3 {
                let cover = cx.cover_where("m.camera_model = %(cam)s", vec![("cam", model.clone().into())]).await?;
                cx.add("top_camera", "가장 많이 쓴 카메라", model.clone(), format!("{}장", commas_i(n)), cover, json!({"m": "cam", "c": model}), J::from(n), J::Null, J::Null, J::Null, J::Null);
                b.insert("cam".into(), n.into());
                b.insert("cam_model".into(), model.into());
            }
        }
    }
    if has {
        let none: P = vec![];
        let v = cx.rank_card("alt_terrain", "가장 높은 곳 (땅 높이)", |d| format!("{} · 사진 위치의 지형 고도", day_txt(d)), None, none.clone()).await?;
        b.insert("alt_terrain".into(), opt_f(v));
        let v = cx.rank_card("alt_exif", "가장 높이 올라간 순간 (기록 고도)", |d| format!("{} · 사진 파일에 적힌 GPS 고도", day_txt(d)), None, none.clone()).await?;
        b.insert("alt_exif".into(), opt_f(v));
        let v = cx.rank_card("alt_low", "가장 낮은 곳 (땅 높이)", |d| format!("{} · 사진 위치의 지형 고도", day_txt(d)), Some(|x| x < 30.0), none.clone()).await?;
        b.insert("alt_low".into(), json!(v.unwrap_or(30.0)));
        let v = cx.rank_card("hottest", "가장 더웠던 사진", |d| format!("{} · 그 날 그 위치의 재분석 기온", day_txt(d)), None, none.clone()).await?;
        b.insert("hot".into(), opt_f(v));
        let v = cx.rank_card("coldest", "가장 추웠던 사진", |d| format!("{} · 그 날 그 위치의 재분석 기온", day_txt(d)), None, none.clone()).await?;
        b.insert("cold".into(), opt_f(v));
        let v = cx.rank_card("wettest", "비가 가장 많이 온 순간", |d| format!("{} · 그 시각의 재분석 강수량", day_txt(d)), None, none.clone()).await?;
        b.insert("wet".into(), opt_f(v));
        let v = cx.rank_card("north", "가장 북쪽에서 찍은 사진", day_txt, None, none.clone()).await?;
        b.insert("north".into(), opt_f(v));
        let v = cx.rank_card("south", "가장 남쪽에서 찍은 사진", day_txt, None, none.clone()).await?;
        b.insert("south".into(), opt_f(v));
        if let Some(h) = b.get("home").and_then(|h| h.as_array()).map(|a| (a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0))) {
            let v = cx
                .rank_card(
                    "farthest_home",
                    "집에서 가장 멀리 간 곳",
                    |d| format!("{} · 사진이 가장 많은 동네에서 직선거리", day_txt(d)),
                    None,
                    vec![("hlat", h.0.into()), ("hlon", h.1.into())],
                )
                .await?;
            b.insert("far_km".into(), opt_f(v));
        }
        let v = cx.rank_card("longest_video", "가장 긴 동영상", day_txt, None, none.clone()).await?;
        b.insert("video".into(), opt_f(v));
        let v = cx.rank_card("biggest_file", "가장 용량이 큰 파일", day_txt, None, none.clone()).await?;
        b.insert("file".into(), opt_f(v));
        let v = cx.rank_card("early_bird", "가장 이른 아침의 사진", |d| format!("{} · 오전 4시 이후 중 가장 이른 시각", day_txt(d)), None, none.clone()).await?;
        b.insert("early".into(), opt_f(v));
        let v = cx
            .rank_card("night_owl", "가장 늦은 밤의 사진", |d| format!("{} · 밤 10시부터 새벽 4시 전까지 중 가장 늦은 시각", day_txt(d)), None, none.clone())
            .await?;
        b.insert("night".into(), opt_f(v));
        if s.ots(3).is_some() {
            let v = cx.rank_card("oldest", "가장 오래된 사진", |_| "촬영 시각 기준".into(), None, none.clone()).await?;
            b.insert("oldest".into(), opt_f(v));
        }
    }
    // 위도가 하나뿐이면(북쪽과 남쪽이 같은 사진) 한 장만 보여 준다
    let cover_of_kind = |cards: &Vec<(Map<String, J>, Option<Uuid>)>, k: &str| cards.iter().position(|c| c.0["kind"] == k).map(|i| (i, cards[i].1));
    if let (Some((_, nc)), Some((si, sc_))) = (cover_of_kind(&cx.cards, "north"), cover_of_kind(&cx.cards, "south")) {
        if nc == sc_ {
            cx.cards.remove(si);
        }
    }
    let ids: Vec<Uuid> = cx.cards.iter().filter_map(|c| c.1).collect();
    let det = details(cx.conn, ids).await?;
    let mut out = Vec::new();
    let mut leaders = std::mem::take(&mut cx.leaders);
    for (mut c, cid) in std::mem::take(&mut cx.cards) {
        let Some(d) = cid.and_then(|id| det.get(&id)) else { continue };
        let kind = c["kind"].as_str().unwrap_or("").to_string();
        c.insert("cover".into(), item(d));
        if rank(&kind).is_none() {
            leaders.push(d.uuid(0));
        }
        out.push(J::Object(c));
    }
    let set: HashSet<Uuid> = leaders.into_iter().collect();
    let mut leaders: Vec<Uuid> = set.into_iter().collect();
    leaders.sort();
    let payload = json!({
        "summary": {"photos": photos, "videos": videos, "days": s.i64(2),
                    "first": s.ots(3).map(|t| J::String(iso_z(&t))).unwrap_or(J::Null),
                    "last": s.ots(4).map(|t| J::String(iso_z(&t))).unwrap_or(J::Null), "with_location": with_loc},
        "cards": out,
        "note": "값이 없는 기록은 카드를 만들지 않았습니다. 기온·지형 고도는 외부 자료를 worker 가 저장해 둔 값이고, 이동 거리는 사진이 찍힌 지점만 이은 직선거리입니다.",
    });
    tracing::info!(
        "records computed user={uid} scope={scope} cards={} in {:.0}ms",
        payload["cards"].as_array().map(|a| a.len()).unwrap_or(0),
        t0.elapsed().as_secs_f64() * 1000.0
    );
    Ok((payload, leaders, J::Object(b)))
}

// ---------------------------------------------------------------- 저장·읽기
async fn load(conn: &Db, uid: i64, scope: &str) -> anyhow::Result<Option<Row>> {
    Ok(conn.q1("SELECT payload, stale, computed_at, version, bounds FROM discover_cache WHERE user_id = %s AND scope = %s", crate::args![uid, scope]).await?)
}

async fn save(conn: &Db, uid: i64, scope: &str, payload: J, leaders: Vec<Uuid>, bounds: J) -> anyhow::Result<()> {
    conn.exec(
        "INSERT INTO discover_cache (user_id, scope, version, payload, leader_ids, bounds, stale, computed_at) VALUES (%s, %s, %s, %s, %s::uuid[], %s, false, now()) \
         ON CONFLICT (user_id, scope) DO UPDATE SET version = EXCLUDED.version, payload = EXCLUDED.payload, leader_ids = EXCLUDED.leader_ids, \
         bounds = EXCLUDED.bounds, stale = false, computed_at = now()",
        crate::args![uid, scope, VERSION, payload, leaders, bounds],
    )
    .await?;
    Ok(())
}

type Key = (i64, String);
static INFLIGHT: LazyLock<Mutex<HashMap<Key, Arc<Notify>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static LAST_START: LazyLock<Mutex<HashMap<Key, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// (사용자, 범위) 행을 다시 계산해 저장한다. 같은 행은 한 번에 하나만 (이미 계산 중이면 기다리거나 건너뛴다).
pub async fn refresh(st: &St, uid: i64, scope: &str, wait: bool) -> bool {
    let key: Key = (uid, scope.to_string());
    let other = {
        let mut g = INFLIGHT.lock().unwrap();
        match g.get(&key) {
            Some(n) => Some(n.clone()),
            None => {
                g.insert(key.clone(), Arc::new(Notify::new()));
                LAST_START.lock().unwrap().insert(key.clone(), Instant::now());
                None
            }
        }
    };
    if let Some(n) = other {
        if wait {
            // notified() 는 만든 순간 이후의 notify_waiters 를 받는다. 이미 끝났으면 최대 120초 대신 바로 확인한다.
            let fut = n.notified();
            tokio::pin!(fut);
            fut.as_mut().enable();
            if INFLIGHT.lock().unwrap().get(&key).map(|x| Arc::ptr_eq(x, &n)).unwrap_or(false) {
                let _ = tokio::time::timeout(Duration::from_secs(120), fut).await;
            }
        }
        return false;
    }
    let r: anyhow::Result<()> = async {
        let mut conn = db::get(&st.pool).await?;
        let (payload, leaders, bounds) = compute(&mut conn, st, uid, scope).await?;
        save(&conn, uid, scope, payload, leaders, bounds).await
    }
    .await;
    let n = INFLIGHT.lock().unwrap().remove(&key);
    if let Some(n) = n {
        n.notify_waiters();
    }
    match r {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("records refresh failed user={uid} scope={scope} ({e:#})");
            false
        }
    }
}

fn refresh_async(st: &St, uid: i64, scope: &str) {
    let key: Key = (uid, scope.to_string());
    if INFLIGHT.lock().unwrap().contains_key(&key) {
        return;
    }
    if LAST_START.lock().unwrap().get(&key).map(|t| t.elapsed().as_secs_f64() < MIN_REFRESH).unwrap_or(false) {
        return;
    }
    let st = st.clone();
    let scope = scope.to_string();
    tokio::spawn(async move {
        refresh(&st, uid, &scope, false).await;
    });
}

fn scope_name(ctx: &Ctx) -> String {
    match ctx.q("scope").as_deref() {
        Some("personal") => "personal".into(),
        Some("shared") => "shared".into(),
        // 0.81.0: 보이는 폴더만 (키를 정렬해 같은 고르기는 같은 캐시를 쓴다)
        Some(v) if v.starts_with("keys:") => {
            let mut k = crate::config::scope_keys(&ctx.st.settings, v).unwrap_or_default();
            k.sort();
            format!("keys:{}", k.join(","))
        }
        _ => "all".into(),
    }
}

fn age(t: DateTime<Utc>) -> f64 {
    (Utc::now() - t).num_milliseconds() as f64 / 1000.0
}

// ---------------------------------------------------------------- "N년 전 오늘"
const TODAY_DATES_SQL: &str = "{with_}
SELECT (v.t AT TIME ZONE %(tz)s)::date AS d, count(*) FROM {base}
WHERE {where} AND to_char(v.t AT TIME ZONE %(tz)s, 'MM-DD') = %(md)s AND (v.t AT TIME ZONE %(tz)s)::date < %(today)s
GROUP BY 1 ORDER BY 1 DESC";

/// 0.71.0: 해마다 따로 카드를 만든다 ("1년 전 오늘", "2년 전 오늘" …). 예전에는 여러 해를 한 카드로 합쳤다. 종류는 `today-<몇 년 전>`.
async fn today_cards(conn: &mut Db, st: &AppState, uid: i64, scope: &str) -> anyhow::Result<Vec<J>> {
    let tz = st.settings.tz();
    let now = Utc::now().with_timezone(&tz);
    let today = now.date_naive();
    let key = (uid, scope.to_string(), today.to_string());
    if let Some(hit) = TODAY.get(&key, 3600.0) {
        return Ok(hit.as_array().cloned().unwrap_or_default());
    }
    let sc = scope_for(st, uid, scope);
    let mut p = base_params(st, &sc);
    p.push(("md", now.format("%m-%d").to_string().into()));
    p.push(("today", today.into()));
    let rows = runq(conn, &sc.fill(TODAY_DATES_SQL), p.clone()).await?;
    let rows: Vec<(NaiveDate, i64)> = rows.iter().filter_map(|r| Some((r.odate(0)?, r.i64(1)))).collect();
    let mut out: Vec<J> = Vec::new();
    for (date, n) in rows.iter().take(12) {
        let (cf, ct) = bounds_ts(*date, *date, &tz);
        let mut pp = p.clone();
        pp.push(("cf", cf.into()));
        pp.push(("ct", ct.into()));
        let cov = runq(conn, &sc.fill(COVER_SQL).replace("{cond}", "v.t >= %(cf)s AND v.t < %(ct)s"), pp).await?;
        let cid = cov.first().and_then(|r| r.ouuid(0));
        let det = match cid {
            Some(c) => details(conn, vec![c]).await?,
            None => HashMap::new(),
        };
        let Some(d) = cid.and_then(|c| det.get(&c)) else { continue };
        let yrs = now.year() - date.year();
        out.push(json!({"kind": format!("today-{yrs}"), "title": "지난 오늘", "headline": format!("{yrs}년 전 오늘"),
            "sub": format!("{}년 {}월 {}일 · {}장", date.year(), now.month(), now.day(), commas_i(*n)),
            "g": {"m": "dates", "d": [date.to_string()]}, "n": n, "v": yrs,
            "d": date.to_string(), "geo": null, "asset": null, "cover": item(d)}));
    }
    TODAY.put(key, J::Array(out.clone()));
    Ok(out)
}

// ---------------------------------------------------------------- 새 기록 (fresh)
async fn fresh_cards(conn: &mut Db, st: &AppState, uid: i64, scope: &str, fx: Option<String>) -> anyhow::Result<Vec<J>> {
    let sc = scope_for(st, uid, scope);
    let p = base_params(st, &sc);
    // 새로 보기를 누르지 않았으면 30분 동안 같은 카드
    let fx = fx.filter(|x| !x.is_empty()).unwrap_or_else(|| (Utc::now().timestamp() / 1800).to_string());
    let seed = format!("{uid}:{scope}:{fx}");
    let cards = match FRESH.get(&seed, 1800.0) {
        Some(c) => c,
        None => {
            let c = fresh::make(conn, &sc, p, st.settings.tz(), &seed).await;
            FRESH.put(seed, c.clone());
            c
        }
    };
    let det = details(conn, cards.iter().map(|c| c.1).collect()).await?;
    Ok(cards
        .into_iter()
        .filter_map(|(mut m, cv)| {
            let d = det.get(&cv)?;
            m.insert("cover".into(), item(d));
            Some(J::Object(m))
        })
        .collect())
}

// ---------------------------------------------------------------- API
pub fn routes() -> Router {
    Router::new()
        .route("/api/discover/records", get(records))
        .route("/api/discover/records/{kind}/photos", get(record_photos))
        .route("/api/discover/here", get(here))
}

async fn records(ctx: Ctx) -> ApiResult {
    let t0 = Instant::now();
    let scope_s = scope_name(&ctx);
    let scope = scope_s.as_str();
    let fx = ctx.q("fx");
    if fx.as_ref().map(|x| x.chars().count() > 40).unwrap_or(false) {
        return Err(ApiError::unprocessable("String should have at most 40 characters"));
    }
    let st = ctx.st.clone();
    let (uid, mut row) = {
        let conn = ctx.db().await?;
        let s = ctx.require_session(&conn).await?;
        (s.user_id, load(&conn, s.user_id, scope).await?)
    };
    if row.as_ref().map(|r| r.i64(3) != VERSION).unwrap_or(true) {
        refresh(&st, uid, scope, true).await;
        let conn = ctx.db().await?;
        row = load(&conn, uid, scope).await?;
        if row.is_none() {
            return Err(ApiError::new(503, "busy").header("Retry-After", "2"));
        }
    }
    let row = row.unwrap();
    let payload = row.v(0).to_json();
    let stale = row.bool(1);
    let computed_at = row.ts(2);
    if stale || age(computed_at) > SOFT_AGE {
        refresh_async(&st, uid, scope);
    }
    let mut cards: Vec<J> = payload["cards"].as_array().cloned().unwrap_or_default();
    // 오늘의 카드와 새 기록은 덤이다: 실패해도 나머지는 보여 준다
    match async {
        let mut conn = ctx.db().await.map_err(|e| anyhow::anyhow!("db {}", e.status))?;
        today_cards(&mut conn, &st, uid, scope).await
    }
    .await
    {
        Ok(tc) => {
            for (i, c) in tc.into_iter().enumerate() {
                cards.insert(i, c);
            }
        }
        Err(e) => tracing::warn!("today card failed ({e:#})"),
    }
    match async {
        let mut conn = ctx.db().await.map_err(|e| anyhow::anyhow!("db {}", e.status))?;
        fresh_cards(&mut conn, &st, uid, scope, fx).await
    }
    .await
    {
        Ok(v) => cards.extend(v),
        Err(e) => tracing::warn!("fresh cards failed ({e:#})"),
    }
    let mut body = payload;
    if !body.is_object() {
        body = json!({});
    }
    body["cards"] = J::Array(cards);
    body["stale"] = J::Bool(stale);
    body["computed_at"] = J::String(iso_z(&computed_at));
    let timing = format!("db;dur={:.1}", t0.elapsed().as_secs_f64() * 1000.0);
    Ok(json_with(&body, &[("Cache-Control", "private, no-store"), ("Server-Timing", &timing)]))
}

fn enc(v: f64, t: &DateTime<Utc>, aid: &Uuid) -> String {
    crate::util::b64url_nopad(json!([v, iso_z(t), aid.to_string()]).to_string().as_bytes())
}

fn dec(c: &str) -> ApiResult<(f64, DateTime<Utc>, String)> {
    let bad = || ApiError::new(400, "invalid cursor");
    let raw = crate::util::b64url_decode(c).ok_or_else(bad)?;
    let v: J = serde_json::from_slice(&raw).map_err(|_| bad())?;
    let a = v.as_array().filter(|a| a.len() == 3).ok_or_else(bad)?;
    let f = a[0].as_f64().ok_or_else(bad)?;
    let t = parse_dt(a[1].as_str().ok_or_else(bad)?).ok_or_else(bad)?.0;
    let id = match &a[2] {
        J::String(s) => s.clone(),
        other => other.to_string(),
    };
    Ok((f, t, id))
}

async fn record_photos(Path(kind): Path<String>, ctx: Ctx) -> ApiResult {
    let scope_s = scope_name(&ctx);
    let scope = scope_s.as_str();
    let limit = ctx.q_int_range("limit", PAGE_DEFAULT, 1, PAGE_MAX)?;
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|x| x.chars().count() > 300).unwrap_or(false) {
        return Err(ApiError::unprocessable("String should have at most 300 characters"));
    }
    let st = ctx.st.clone();
    let mut conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let uid = session.user_id;
    let row = load(&conn, uid, scope).await?;
    let mut card: Option<J> = row
        .as_ref()
        .and_then(|r| r.v(0).to_json()["cards"].as_array().and_then(|a| a.iter().find(|c| c["kind"] == kind.as_str()).cloned()));
    if card.is_none() && kind.starts_with("today") {
        let all = today_cards(&mut conn, &st, uid, scope).await?;
        // 예전 이름("today")은 가장 최근 해로 연결한다
        card = all.iter().find(|c| c["kind"] == kind.as_str()).cloned().or_else(|| if kind == "today" { all.first().cloned() } else { None });
    }
    if card.is_none() && kind.starts_with("fx-") {
        card = fresh::untoken(&kind).map(|g| json!({"kind": kind, "g": g}));
    }
    let Some(card) = card else { return Err(ApiError::new(404, "no such record")) };
    let g = card["g"].clone();
    let sc = scope_for(&st, uid, scope);
    let mut p = base_params(&st, &sc);
    p.push(("lim", (limit + 1).into()));
    if let Some(c) = &cursor {
        let (cv, ct, cid) = dec(c)?;
        p.push(("cv", cv.into()));
        p.push(("ct", ct.into()));
        p.push(("cid", cid.into()));
    }
    let mut tag_kind: Option<String> = None;
    let sql = if g["m"] == "rank" {
        let Some((val, ok, dirn)) = rank(&kind) else { return Err(ApiError::new(404, "no such record")) };
        if kind == "farthest_home" {
            p.push(("hlat", g["hl"].as_f64().unwrap_or(0.0).into()));
            p.push(("hlon", g["ho"].as_f64().unwrap_or(0.0).into()));
        }
        let op = if dirn == "DESC" { "<" } else { ">" };
        let cur = if cursor.is_some() { format!(" AND ({val}, v.t, v.asset_id) {op} (%(cv)s, %(ct)s, %(cid)s::uuid)") } else { String::new() };
        tag_kind = Some(kind.clone());
        format!("{{with_}}\nSELECT v.asset_id, {val}, v.t FROM {{base}} WHERE {{where}} AND {ok}{cur} ORDER BY 2 {dirn}, v.t {dirn}, v.asset_id {dirn} LIMIT %(lim)s")
    } else {
        let Some((cond, extra)) = fresh::g_cond(&g) else { return Err(ApiError::new(404, "no such record")) };
        p.extend(extra);
        let cur = if cursor.is_some() { " AND (v.t, v.asset_id) < (%(ct)s, %(cid)s::uuid)" } else { "" };
        format!("{{with_}}\nSELECT v.asset_id, 0::float8, v.t FROM {{base}} WHERE {{where}} AND {cond}{cur} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(lim)s")
    };
    let rows = runq(&mut conn, &sc.fill(&sql), p).await?;
    let more = rows.len() as i64 > limit;
    let page: Vec<&Row> = rows.iter().take(limit as usize).collect();
    let det = details(&mut conn, page.iter().map(|r| r.uuid(0)).collect()).await?;
    let mut items = Vec::new();
    for r in &page {
        let Some(d) = det.get(&r.uuid(0)) else { continue };
        let mut it = item(d);
        if let (Some(k), Some(v)) = (&tag_kind, r.of64(1)) {
            it["tag"] = J::String(fmt(k, v));
        }
        items.push(it);
    }
    let nxt = match page.last() {
        Some(last) if more => J::String(enc(last.of64(1).unwrap_or(0.0), &last.ts(2), &last.uuid(0))),
        _ => J::Null,
    };
    let total = card.get("n").cloned().unwrap_or(J::Null);
    Ok(json_with(&json!({"items": items, "next_cursor": nxt, "total": total}), &[("Cache-Control", "private, no-store")]))
}

async fn here(ctx: Ctx) -> ApiResult {
    let scope_s = scope_name(&ctx);
    let scope = scope_s.as_str();
    let lat = ctx.q_float_req("lat", -90.0, 90.0)?;
    let lon = ctx.q_float_req("lon", -180.0, 180.0)?;
    let alt = ctx.q_float_opt("alt")?;
    if let Some(a) = alt {
        if !(-1000.0..=10000.0).contains(&a) {
            return Err(ApiError::unprocessable("alt out of range"));
        }
    }
    let st = ctx.st.clone();
    let mut conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let row = load(&conn, session.user_id, scope).await?;
    let b = row.as_ref().map(|r| r.v(4).to_json()).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
    let sc = scope_for(&st, session.user_id, scope);
    let mut p = sc.params.clone();
    p.push(("lat", lat.into()));
    p.push(("lon", lon.into()));
    let near = runq(
        &mut conn,
        &sc.fill(
            "{with_}\nSELECT min(6371 * 2 * asin(sqrt(least(1, power(sin(radians(m.gps_latitude - %(lat)s) / 2), 2) + cos(radians(%(lat)s)) \
             * cos(radians(m.gps_latitude)) * power(sin(radians(m.gps_longitude - %(lon)s) / 2), 2))))) FROM {base} WHERE {where} \
             AND m.gps_latitude BETWEEN %(lat)s - 1.5 AND %(lat)s + 1.5 AND m.gps_longitude BETWEEN %(lon)s - 1.5 AND %(lon)s + 1.5",
        ),
        p.clone(),
    )
    .await?;
    let total = runq(&mut conn, &sc.fill("{with_}\nSELECT count(*) FROM {base} WHERE {where} AND m.gps_latitude IS NOT NULL"), p).await?.first().map(|r| r.i64(0)).unwrap_or(0);
    let km = near.first().and_then(|r| r.of64(0));
    let mut recs = Vec::new();
    if total > 0 {
        let bf = |k: &str| b.get(k).and_then(|v| v.as_f64());
        if let Some(n) = bf("north") {
            if lat > n {
                recs.push(json!({"kind": "north", "mine": lat, "best": n}));
            }
        }
        if let Some(s) = bf("south") {
            if lat < s {
                recs.push(json!({"kind": "south", "mine": lat, "best": s}));
            }
        }
        if let (Some(a), Some(best)) = (alt, bf("alt_exif")) {
            if a > best {
                recs.push(json!({"kind": "alt_exif", "mine": a, "best": best}));
            }
        }
        if let (Some(h), Some(far)) = (b.get("home").and_then(|h| h.as_array()).filter(|h| h.len() == 2), bf("far_km")) {
            let (la1, lo1) = (h[0].as_f64().unwrap_or(0.0).to_radians(), h[1].as_f64().unwrap_or(0.0).to_radians());
            let (la2, lo2) = (lat.to_radians(), lon.to_radians());
            let x = ((la2 - la1) / 2.0).sin().powi(2) + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
            let d = 6371.0 * 2.0 * x.min(1.0).sqrt().asin();
            if d > far {
                recs.push(json!({"kind": "farthest_home", "mine": d, "best": far}));
            }
        }
    }
    Ok(json_with(&json!({"nearest_km": km, "total_located": total, "records": recs}), &[("Cache-Control", "private, no-store")]))
}

// ---------------------------------------------------------------- 뒤에서 미리 계산
const ACTIVE_SQL: &str =
    "SELECT DISTINCT user_id FROM sessions WHERE revoked_at IS NULL AND expires_at > now() AND last_seen_at > now() - interval '14 days'";

/// 낡았거나 없는 행을 한 번에 하나씩 다시 계산한다 (느린 NAS 에서 다른 요청을 막지 않게 조금씩).
pub async fn run_background(st: St) {
    tracing::info!("records background started");
    tokio::time::sleep(Duration::from_secs(90)).await;
    loop {
        // 앱을 쓰는 동안(10분)만 미리 계산한다. 아무도 안 쓰면 DB 를 건드리지 않는다 (디스크가 잠들 수 있게).
        if !super::library::active_within(600) {
            tokio::time::sleep(Duration::from_secs(45)).await;
            continue;
        }
        let r: anyhow::Result<Vec<(i32, i64, &'static str)>> = async {
            let mut todo = Vec::new();
            let conn = db::get(&st.pool).await?;
            for u in conn.q(ACTIVE_SQL, vec![]).await? {
                let uid = u.i64(0);
                let have: HashMap<String, Row> = conn
                    .q("SELECT scope, stale, computed_at, version FROM discover_cache WHERE user_id = %s", crate::args![uid])
                    .await?
                    .into_iter()
                    .map(|r| (r.s(0), r))
                    .collect();
                for sc in SCOPES {
                    match have.get(sc) {
                        None => todo.push((0, uid, sc)),
                        Some(r) if r.i64(3) != VERSION => todo.push((0, uid, sc)),
                        Some(r) => {
                            let a = age(r.ts(2));
                            if (r.bool(1) && a > MIN_REFRESH) || a > MAX_AGE {
                                todo.push((1, uid, sc));
                            }
                        }
                    }
                }
            }
            todo.sort();
            Ok(todo)
        }
        .await;
        match r {
            Ok(todo) => {
                if let Some((_, uid, sc)) = todo.first() {
                    refresh(&st, *uid, sc, false).await;
                }
            }
            Err(e) => tracing::warn!("records background error ({e:#})"),
        }
        tokio::time::sleep(Duration::from_secs(45)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(clock(4.0 * 60.0 + 5.0), "새벽 4시 05분");
        assert_eq!(clock(25.0 * 60.0), "새벽 1시 00분");
        assert_eq!(clock(12.0 * 60.0), "오후 12시 00분");
        assert_eq!(dur(3725.0), "1시간 2분");
        assert_eq!(dur(75.5), "1분 15초");
        assert_eq!(size(1.5e9), "1.50GB");
        assert_eq!(fmt("alt_exif", 1234.4), "1,234m");
        assert_eq!(fmt("south", -33.856), "남위 33.86°");
        assert_eq!(fmt("oldest", 0.0), "1970.01.01");
    }
}
