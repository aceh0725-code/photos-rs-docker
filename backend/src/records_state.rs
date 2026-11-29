//! 발견 > 기록 캐시(discover_cache)를 낡게 만드는 쪽 (예전 app/records_state.py). worker 가 사진이 바뀔 때 부른다.
//! 기록에 영향을 줄 수 있는 변화만 stale 로 표시한다. 실패해도 사진 처리를 막지 않는다.
use chrono::{DateTime, Datelike, Duration, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use serde_json::Value as J;
use std::collections::HashSet;

use crate::args;
use crate::db::{Arg, Db, RowExt};

pub const VERSION: i64 = 3;

const FACTS_SQL: &str = "
SELECT v.t, v.media_type, v.file_size, m.gps_latitude, m.gps_longitude, m.gps_altitude_m, m.duration_seconds, m.camera_model, m.capture_tz, m.capture_tz_min,
       CASE WHEN e.weather_status = 'linked' THEN e.temperature_c END, CASE WHEN e.weather_status = 'linked' THEN e.precipitation_mm END,
       CASE WHEN e.elevation_status = 'linked' THEN el.elevation_m END
FROM asset_vis v LEFT JOIN asset_metadata m ON m.asset_id = v.asset_id LEFT JOIN asset_env e ON e.asset_id = v.asset_id
     LEFT JOIN env_elevation el ON el.id = e.elevation_id
WHERE v.asset_id = %s";

const COUNTS_SQL: &str = "
SELECT (SELECT count(*) FROM asset_vis WHERE t >= %(d0)s AND t < %(d1)s),
       (SELECT count(*) FROM asset_vis WHERE t >= %(m0)s AND t < %(m1)s),
       (SELECT count(*) FROM asset_vis WHERE t >= %(y0)s AND t < %(y1)s)";

pub struct Facts {
    pub t: Option<DateTime<Utc>>,
    pub type_: String,
    pub size: Option<f64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f64>,
    pub dur: Option<f64>,
    pub cam: Option<String>,
    pub temp: Option<f64>,
    pub precip: Option<f64>,
    pub el: Option<f64>,
    pub ctz: Option<String>,
    pub cmin: Option<i64>,
}

async fn mark(conn: &Db, keys: &[(i64, String)]) -> anyhow::Result<()> {
    for (uid, sc) in keys {
        conn.exec(
            "UPDATE discover_cache SET stale = true WHERE user_id = %s AND scope = %s AND NOT stale",
            args![*uid, sc.clone()],
        )
        .await?;
    }
    Ok(())
}

pub async fn mark_all(conn: &Db) -> anyhow::Result<()> {
    conn.exec("UPDATE discover_cache SET stale = true WHERE NOT stale", args![]).await?;
    Ok(())
}

/// 사진이 찍힌 곳의 시계 시각 (분 단위 hour, minute)
fn clock_of(f: &Facts, tz: &Tz) -> Option<(u32, u32)> {
    let t = f.t?;
    if f.ctz.as_deref() == Some("offset") {
        if let Some(m) = f.cmin {
            let x = t + Duration::minutes(m);
            return Some((x.hour(), x.minute()));
        }
    }
    if f.ctz.as_deref() == Some("utc") {
        if let Some(lon) = f.lon {
            let h = crate::util::round_to(lon / 15.0, 0) as i64;
            let x = t + Duration::hours(h);
            return Some((x.hour(), x.minute()));
        }
    }
    let x = t.with_timezone(tz);
    Some((x.hour(), x.minute()))
}

fn bnum(b: &J, k: &str) -> Option<f64> {
    b.get(k).and_then(|v| v.as_f64())
}

pub fn beats(b: &J, f: &Facts, tz: &Tz, counts: Option<(i64, i64, i64)>) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let mut gt = |out: &mut Vec<&'static str>, k: &'static str, v: Option<f64>| {
        if let Some(v) = v {
            if bnum(b, k).map(|x| v >= x).unwrap_or(true) {
                out.push(k);
            }
        }
    };
    let lt = |out: &mut Vec<&'static str>, k: &'static str, v: Option<f64>| {
        if let Some(v) = v {
            if bnum(b, k).map(|x| v <= x).unwrap_or(true) {
                out.push(k);
            }
        }
    };
    gt(&mut out, "hot", f.temp);
    lt(&mut out, "cold", f.temp);
    gt(&mut out, "wet", f.precip.filter(|p| *p > 0.0));
    gt(&mut out, "alt_terrain", f.el);
    lt(&mut out, "alt_low", f.el);
    gt(&mut out, "alt_exif", f.alt);
    gt(&mut out, "north", f.lat);
    lt(&mut out, "south", f.lat);
    if f.type_ == "video" {
        gt(&mut out, "video", f.dur);
    }
    gt(&mut out, "file", f.size);
    if let Some(t) = f.t {
        let ts = t.timestamp_micros() as f64 / 1e6;
        if bnum(b, "oldest").map(|x| ts <= x).unwrap_or(true) {
            out.push("oldest");
        }
        if let Some((h, m)) = clock_of(f, tz) {
            let mins = (h * 60 + m) as f64;
            if mins >= 240.0 {
                lt(&mut out, "early", Some(mins));
            }
            if h >= 22 || h < 4 {
                gt(&mut out, "night", Some(mins + if h < 4 { 1440.0 } else { 0.0 }));
            }
        }
        if let Some((d, mo, y)) = counts {
            for (k, n) in [("day_n", d), ("month_n", mo), ("year_n", y)] {
                if bnum(b, k).map(|x| n as f64 >= x).unwrap_or(true) {
                    out.push(k);
                }
            }
        }
    }
    if let (Some(lat), Some(lon)) = (f.lat, f.lon) {
        match b.get("home").filter(|h| !h.is_null()) {
            None => out.push("home"),
            Some(h) => {
                let (hl, ho) = (h.get(0).and_then(|v| v.as_f64()).unwrap_or(0.0), h.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0));
                let (la1, lo1, la2, lo2) = (hl.to_radians(), ho.to_radians(), lat.to_radians(), lon.to_radians());
                let a = ((la2 - la1) / 2.0).sin().powi(2) + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
                let km = 6371.0 * 2.0 * a.min(1.0).sqrt().asin();
                if bnum(b, "far_km").map(|x| km >= x).unwrap_or(true) {
                    out.push("far");
                }
            }
        }
    }
    if let Some(cam) = &f.cam {
        let bcam = b.get("cam").filter(|v| !v.is_null());
        if bcam.is_none() || b.get("cam_model").and_then(|v| v.as_str()) == Some(cam.as_str()) {
            out.push("cam");
        }
    }
    out
}

fn local_midnight(tz: &Tz, y: i32, m: u32, d: u32) -> DateTime<Utc> {
    tz.with_ymd_and_hms(y, m, d, 0, 0, 0)
        .earliest()
        .map(|x| x.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap())
}

pub async fn note_added(conn: &Db, asset_id: uuid::Uuid, tzname: &str) -> bool {
    match note_added_inner(conn, asset_id, tzname).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("records note_added failed: {e}");
            false
        }
    }
}

async fn note_added_inner(conn: &Db, asset_id: uuid::Uuid, tzname: &str) -> anyhow::Result<bool> {
    let rows = conn
        .q("SELECT user_id, scope, bounds FROM discover_cache WHERE NOT stale AND version = %s", args![VERSION])
        .await?;
    if rows.is_empty() {
        return Ok(false);
    }
    let Some(r) = conn.q1(FACTS_SQL, args![asset_id]).await? else { return Ok(false) };
    let tz: Tz = tzname.parse().unwrap_or(chrono_tz::Asia::Seoul);
    let f = Facts {
        t: r.ots(0),
        type_: r.s(1),
        size: r.of64(2),
        lat: r.of64(3),
        lon: r.of64(4),
        alt: r.of64(5),
        dur: r.of64(6),
        cam: r.os(7),
        ctz: r.os(8),
        cmin: r.oi64(9),
        temp: r.of64(10),
        precip: r.of64(11),
        el: r.of64(12),
    };
    let mut counts = None;
    if let Some(t) = f.t {
        let lt = t.with_timezone(&tz);
        let d0 = local_midnight(&tz, lt.year(), lt.month(), lt.day());
        let next_day = lt.date_naive() + Duration::days(1);
        let d1 = local_midnight(&tz, next_day.year(), next_day.month(), next_day.day());
        let m0 = local_midnight(&tz, lt.year(), lt.month(), 1);
        let (ny, nm) = if lt.month() == 12 { (lt.year() + 1, 1) } else { (lt.year(), lt.month() + 1) };
        let m1 = local_midnight(&tz, ny, nm, 1);
        let y0 = local_midnight(&tz, lt.year(), 1, 1);
        let y1 = local_midnight(&tz, lt.year() + 1, 1, 1);
        let c = conn
            .qn1(
                COUNTS_SQL,
                vec![
                    ("d0", Arg::Ts(d0)),
                    ("d1", Arg::Ts(d1)),
                    ("m0", Arg::Ts(m0)),
                    ("m1", Arg::Ts(m1)),
                    ("y0", Arg::Ts(y0)),
                    ("y1", Arg::Ts(y1)),
                ],
            )
            .await?;
        counts = c.map(|c| (c.i64(0), c.i64(1), c.i64(2)));
    }
    let mut hit = Vec::new();
    for row in &rows {
        let b = row.json(2);
        let b = if b.is_null() { J::Object(Default::default()) } else { b };
        if !beats(&b, &f, &tz, counts).is_empty() {
            hit.push((row.i64(0), row.s(1)));
        }
    }
    if !hit.is_empty() {
        mark(conn, &hit).await?;
    }
    Ok(!hit.is_empty())
}

pub async fn note_removed(conn: &Db, asset_ids: &[uuid::Uuid], tzname: &str) -> bool {
    match note_removed_inner(conn, asset_ids, tzname).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("records note_removed failed: {e}");
            false
        }
    }
}

async fn note_removed_inner(conn: &Db, ids: &[uuid::Uuid], tzname: &str) -> anyhow::Result<bool> {
    if ids.is_empty() {
        return Ok(false);
    }
    let mut n = conn
        .exec(
            "UPDATE discover_cache SET stale = true WHERE NOT stale AND leader_ids && %s::uuid[]",
            args![ids.to_vec()],
        )
        .await?;
    let rows = conn
        .q("SELECT user_id, scope, bounds FROM discover_cache WHERE NOT stale AND version = %s", args![VERSION])
        .await?;
    if !rows.is_empty() {
        let tz: Tz = tzname.parse().unwrap_or(chrono_tz::Asia::Seoul);
        let ts: Vec<DateTime<Utc>> = conn
            .q("SELECT t FROM asset_vis WHERE asset_id = ANY(%s::uuid[])", args![ids.to_vec()])
            .await?
            .iter()
            .filter_map(|r| r.ots(0))
            .collect();
        let mut hit: HashSet<(i64, String)> = HashSet::new();
        let bounds: Vec<(i64, String, J)> = rows.iter().map(|r| (r.i64(0), r.s(1), r.json(2))).collect();
        if ts.len() < ids.len() {
            for (u, s, b) in &bounds {
                if b.get("day_d").map(|v| !v.is_null()).unwrap_or(false) {
                    hit.insert((*u, s.clone()));
                }
            }
        }
        for t in &ts {
            let lt = t.with_timezone(&tz);
            let d = lt.format("%Y-%m-%d").to_string();
            let ym = lt.format("%Y-%m").to_string();
            let y = lt.year().to_string();
            for (u, s, b) in &bounds {
                let gs = |k: &str| b.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
                let st = b.get("streak").and_then(|v| v.as_array()).filter(|a| a.len() >= 2);
                let in_streak = st
                    .map(|a| {
                        let (s0, s1) = (a[0].as_str().unwrap_or(""), a[1].as_str().unwrap_or(""));
                        s0 <= d.as_str() && d.as_str() <= s1
                    })
                    .unwrap_or(false);
                if gs("day_d").as_deref() == Some(d.as_str())
                    || gs("month_ym").as_deref() == Some(ym.as_str())
                    || gs("year_y").as_deref() == Some(y.as_str())
                    || gs("far_d").as_deref() == Some(d.as_str())
                    || in_streak
                {
                    hit.insert((*u, s.clone()));
                }
            }
        }
        if !hit.is_empty() {
            let v: Vec<(i64, String)> = hit.into_iter().collect();
            mark(conn, &v).await?;
            n += v.len();
        }
    }
    Ok(n > 0)
}
