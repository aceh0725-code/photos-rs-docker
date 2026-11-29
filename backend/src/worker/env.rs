//! 촬영 당시 날씨·지형 고도 수집 (예전 worker/env.py). worker 만 외부에 나간다.
//!
//! 흐름 (1분마다, 시간 예산 안에서): 보충(EXIF 고도·시간대 근거) → 등록(GPS 가 있는 사진마다 asset_env 행) → 날씨 → 지형 고도
//! - 날씨: Open-Meteo Historical Weather. 위치 0.1° 칸 × 현지 날짜 하나를 한 행으로 두고 같은 칸·날짜의 사진이 함께 쓴다.
//! - 지형 고도: Open-Meteo Elevation. 0.001° 칸마다 한 번, 100곳씩 묶어 받는다.
//! - 값이 없다고 답한 것은 다시 묻지 않는다. 일시적 오류는 간격을 4배씩 늘려 5번까지, 그 뒤에는 30일에 한 번.
//! - 요청은 차례로 보내고, 최소 간격과 하루 상한을 지킨다. 속도 제한(429)이면 15분 쉰다.
//! - 보내는 값은 줄인 좌표와 날짜뿐이다.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, Duration as CDur, FixedOffset, NaiveDate, NaiveDateTime, Timelike, Utc};
use serde_json::{json, Map, Value as J};
use uuid::Uuid;

use super::Stop;
use crate::config::Settings;
use crate::db::{Arg, Db, RowExt};
use crate::envdata as ed;

const ALLOWED_HOSTS: &[&str] = &["archive-api.open-meteo.com", "api.open-meteo.com"];
const MAX_RESPONSE: usize = 8 * 1024 * 1024;
const MAX_SPAN_DAYS: i64 = 31;
const MAX_GAP_DAYS: i64 = 3;
const ELEVATION_BATCH: usize = 100;
const MAX_TRIES: i64 = 5;
const BACKOFF_BASE_S: i64 = 300;
const LONG_RETRY_DAYS: i64 = 30;
const RATE_LIMIT_COOLDOWN_S: u64 = 900;
pub const BUDGET_SECONDS: f64 = 45.0;
const BATCH_ROWS: i64 = 300;
const EXIF_BATCH: i64 = 200;
const REGISTER_BATCH: i64 = 2000;
const HOUSEKEEPING_EVERY_S: u64 = 1800;

#[derive(Debug)]
enum PErr {
    RateLimited,
    Other(String),
}

static COOLDOWN_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_HOUSEKEEPING: Mutex<Option<Instant>> = Mutex::new(None);

fn cooling() -> Option<Duration> {
    let g = COOLDOWN_UNTIL.lock().unwrap();
    g.and_then(|t| t.checked_duration_since(Instant::now())).filter(|d| !d.is_zero())
}

fn start_cooldown() {
    *COOLDOWN_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(RATE_LIMIT_COOLDOWN_S));
}

// ---------------------------------------------------------------- 공급자 (Open-Meteo)

struct OpenMeteo {
    client: reqwest::Client,
}

struct WeatherRes {
    timezone: Option<String>,
    off: Option<i64>,
    days: HashMap<NaiveDate, (Map<String, J>, Map<String, J>)>,
}

impl OpenMeteo {
    fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("gallery-env/1")
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();
        OpenMeteo { client }
    }

    async fn get(&self, host: &str, path: &str, params: &[(&str, String)]) -> Result<Map<String, J>, PErr> {
        if !ALLOWED_HOSTS.contains(&host) {
            return Err(PErr::Other("host_not_allowed".into()));
        }
        let qs: String = params
            .iter()
            .map(|(k, v)| {
                let enc: String = form_urlencoded::byte_serialize(v.as_bytes()).collect::<String>().replace("%2C", ",");
                format!("{k}={enc}")
            })
            .collect::<Vec<_>>()
            .join("&");
        let url = format!("https://{host}{path}?{qs}");
        let mut r = match self.client.get(&url).header("Accept", "application/json").send().await {
            Ok(r) => r,
            Err(e) => return Err(PErr::Other(if e.is_timeout() { "TimeoutError".into() } else { "URLError".into() })),
        };
        let code = r.status().as_u16();
        if code == 429 {
            return Err(PErr::RateLimited);
        }
        if (400..500).contains(&code) {
            let body = r.bytes().await.unwrap_or_default();
            let reason = serde_json::from_slice::<J>(&body[..body.len().min(65536)])
                .ok()
                .and_then(|v| v.get("reason").map(|x| x.as_str().map(|s| s.to_string()).unwrap_or_else(|| x.to_string())))
                .unwrap_or_default()
                .to_lowercase();
            if reason.contains("limit") && reason.contains("exceed") {
                return Err(PErr::RateLimited);
            }
            return Err(PErr::Other(format!("http_{code}")));
        }
        if code >= 300 {
            return Err(PErr::Other(format!("http_{code}")));
        }
        let mut raw = Vec::new();
        loop {
            match r.chunk().await {
                Ok(Some(c)) => {
                    raw.extend_from_slice(&c);
                    if raw.len() > MAX_RESPONSE {
                        return Err(PErr::Other("too_large".into()));
                    }
                }
                Ok(None) => break,
                Err(_) => return Err(PErr::Other("OSError".into())),
            }
        }
        let data: J = serde_json::from_slice(&raw).map_err(|_| PErr::Other("bad_json".into()))?;
        match data {
            J::Object(m) if !m.get("error").map(truthy).unwrap_or(false) => Ok(m),
            _ => Err(PErr::Other("provider_error".into())),
        }
    }

    async fn weather(&self, lat: f64, lon: f64, start: NaiveDate, end: NaiveDate) -> Result<WeatherRes, PErr> {
        let data = self
            .get(
                "archive-api.open-meteo.com",
                "/v1/archive",
                &[
                    ("latitude", format!("{lat:.2}")),
                    ("longitude", format!("{lon:.2}")),
                    ("start_date", start.to_string()),
                    ("end_date", end.to_string()),
                    ("hourly", ed::HOURLY_VARS.join(",")),
                    ("daily", ed::DAILY_VARS.join(",")),
                    ("timezone", "auto".into()),
                ],
            )
            .await?;
        let mut days: HashMap<NaiveDate, (Map<String, J>, Map<String, J>)> = HashMap::new();
        let empty_hourly = || {
            let mut m = Map::new();
            for v in ed::HOURLY_VARS {
                m.insert(v.into(), J::Array(vec![J::Null; 24]));
            }
            m
        };
        let empty = Map::new();
        let hourly = data.get("hourly").and_then(|v| v.as_object()).unwrap_or(&empty);
        if let Some(times) = hourly.get("time").and_then(|v| v.as_array()) {
            for (i, t) in times.iter().enumerate() {
                let Some(t) = t.as_str() else { continue };
                let Some(d) = t.get(..10).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) else { continue };
                let Some(h) = t.get(11..13).and_then(|s| s.parse::<usize>().ok()) else { continue };
                if h >= 24 {
                    continue;
                }
                let day = days.entry(d).or_insert_with(|| (empty_hourly(), Map::new()));
                for v in ed::HOURLY_VARS {
                    if let Some(x) = hourly.get(v).and_then(|a| a.as_array()).and_then(|a| a.get(i)) {
                        day.0[v][h] = ed::clean(v, x).unwrap_or(J::Null);
                    }
                }
            }
        }
        let daily = data.get("daily").and_then(|v| v.as_object()).unwrap_or(&empty);
        if let Some(times) = daily.get("time").and_then(|v| v.as_array()) {
            for (i, t) in times.iter().enumerate() {
                let Some(d) = t.as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) else { continue };
                let day = days.entry(d).or_insert_with(|| (empty_hourly(), Map::new()));
                for v in ed::DAILY_VARS {
                    if let Some(x) = daily.get(v).and_then(|a| a.as_array()).and_then(|a| a.get(i)) {
                        day.1.insert(v.into(), ed::clean(v, x).unwrap_or(J::Null));
                    }
                }
            }
        }
        let off = data.get("utc_offset_seconds").and_then(|v| v.as_i64()).filter(|o| o.abs() <= 18 * 3600);
        let off = if data.get("utc_offset_seconds").map(|v| v.is_i64() || v.is_u64()).unwrap_or(false) { off } else { None };
        Ok(WeatherRes { timezone: data.get("timezone").and_then(|v| v.as_str()).map(|s| s.to_string()), off, days })
    }

    async fn elevation(&self, points: &[(f64, f64)]) -> Result<Vec<Option<f64>>, PErr> {
        if points.is_empty() || points.len() > ELEVATION_BATCH {
            return Err(PErr::Other("bad_batch".into()));
        }
        let data = self
            .get(
                "api.open-meteo.com",
                "/v1/elevation",
                &[
                    ("latitude", points.iter().map(|p| format!("{:.3}", p.0)).collect::<Vec<_>>().join(",")),
                    ("longitude", points.iter().map(|p| format!("{:.3}", p.1)).collect::<Vec<_>>().join(",")),
                ],
            )
            .await?;
        let arr = data.get("elevation").and_then(|v| v.as_array()).filter(|a| a.len() == points.len());
        let Some(arr) = arr else { return Err(PErr::Other("bad_elevation_shape".into())) };
        Ok(arr.iter().map(ed::clean_elevation).collect())
    }
}

fn truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64() != Some(0.0),
        J::String(s) => !s.is_empty(),
        J::Array(a) => !a.is_empty(),
        J::Object(o) => !o.is_empty(),
    }
}

// ---------------------------------------------------------------- 한 번의 실행

#[derive(Default)]
struct Stats {
    calls: i64,
    errors: i64,
    rate_limited: i64,
    cache_hits: i64,
    weather_linked: i64,
    elevation_linked: i64,
}

struct Run<'a> {
    conn: &'a Db,
    settings: &'a Settings,
    provider: OpenMeteo,
    stop: &'a Stop,
    t0: Instant,
    budget: f64,
    last_call: Option<Instant>,
    stats: Stats,
}

#[derive(Default)]
struct Inc {
    calls: i64,
    errors: i64,
    rate_limited: i64,
    cache_hits: i64,
    linked: i64,
}

impl<'a> Run<'a> {
    fn over(&self) -> bool {
        self.stop.is_set() || self.t0.elapsed().as_secs_f64() >= self.budget
    }

    async fn today_calls(&self) -> anyhow::Result<i64> {
        Ok(self
            .conn
            .q1("SELECT COALESCE(SUM(calls), 0)::bigint FROM env_call_stat WHERE day = (now() AT TIME ZONE 'UTC')::date", vec![])
            .await?
            .map(|r| r.i64(0))
            .unwrap_or(0))
    }

    async fn can_call(&self) -> anyhow::Result<bool> {
        Ok(!self.over() && self.today_calls().await? < self.settings.env_daily_call_cap)
    }

    async fn pace(&mut self) {
        if let Some(last) = self.last_call {
            let wait = self.settings.env_min_interval_seconds - last.elapsed().as_secs_f64();
            if wait > 0.0 {
                self.stop.wait(Duration::from_secs_f64(wait)).await;
            }
        }
        self.last_call = Some(Instant::now());
    }

    async fn stat(&self, kind: &str, inc: Inc) -> anyhow::Result<()> {
        self.conn
            .exec(
                "INSERT INTO env_call_stat (day, kind, calls, errors, rate_limited, cache_hits, linked) \
                 VALUES ((now() AT TIME ZONE 'UTC')::date, %s, %s, %s, %s, %s, %s) \
                 ON CONFLICT (day, kind) DO UPDATE SET calls = env_call_stat.calls + EXCLUDED.calls, \
                 errors = env_call_stat.errors + EXCLUDED.errors, rate_limited = env_call_stat.rate_limited + EXCLUDED.rate_limited, \
                 cache_hits = env_call_stat.cache_hits + EXCLUDED.cache_hits, linked = env_call_stat.linked + EXCLUDED.linked",
                crate::args![kind, inc.calls, inc.errors, inc.rate_limited, inc.cache_hits, inc.linked],
            )
            .await?;
        Ok(())
    }
}

/// 다음 시도까지의 간격. 최대 횟수를 넘으면 30일 뒤.
fn backoff(tries: i64) -> (i64, String) {
    if tries >= MAX_TRIES {
        return (tries, format!("{} seconds", LONG_RETRY_DAYS * 86400));
    }
    (tries, format!("{} seconds", BACKOFF_BASE_S * 4i64.pow((tries - 1).max(0) as u32)))
}

// ---------------------------------------------------------------- 보충 · 등록 · 정리

async fn backfill_exif(run: &Run<'_>) -> anyhow::Result<i64> {
    let rows = run
        .conn
        .q(
            "SELECT a.id, a.media_type, a.source_key, a.relative_path, a.capture_time FROM asset_metadata m JOIN assets a ON a.id = m.asset_id \
             WHERE m.env_exif_v IS NULL AND m.gps_latitude IS NOT NULL AND a.status IN ('active', 'processing') \
             ORDER BY a.effective_time DESC NULLS LAST LIMIT %s",
            crate::args![EXIF_BATCH],
        )
        .await?;
    let mut done = 0;
    for row in rows {
        if run.over() {
            break;
        }
        let (aid, kind, skey, rel, ctime) = (row.uuid(0), row.s(1), row.s(2), row.s(3), row.ots(4));
        let mut info: (Option<f64>, Option<i64>, Option<String>, Option<i64>) =
            (None, None, ctime.map(|_| "utc".to_string()), None);
        let mut version = 1i64;
        if kind == "image" {
            let path = run.settings.source(&skey).and_then(|s| super::full_path(s, &rel).ok());
            let got = match path {
                Some(p) => tokio::task::spawn_blocking(move || super::metadata::env_exif(&p).ok()).await.ok().flatten(),
                None => None,
            };
            match got {
                Some(v) => info = v,
                None => {
                    // 파일이 없거나 읽을 수 없다: 다시 시도하지 않게 0 으로 표시 (시간대는 추정으로 본다)
                    info = (None, None, ctime.map(|_| "assumed".to_string()), None);
                    version = 0;
                }
            }
        }
        run.conn
            .exec(
                "UPDATE asset_metadata SET gps_altitude_m = %s, gps_altitude_ref = %s, capture_tz = %s, capture_tz_min = %s, env_exif_v = %s \
                 WHERE asset_id = %s",
                crate::args![info.0, info.1, info.2, info.3, version, aid],
            )
            .await?;
        done += 1;
    }
    Ok(done)
}

async fn register(run: &Run<'_>) -> anyhow::Result<i64> {
    Ok(run
        .conn
        .exec(
            "INSERT INTO asset_env (asset_id, src_lat, src_lon, src_time, weather_status, elevation_status) \
             SELECT a.id, m.gps_latitude, m.gps_longitude, a.capture_time, \
             CASE WHEN a.capture_time IS NULL THEN 'no_datetime' ELSE 'pending' END, 'pending' \
             FROM assets a JOIN asset_metadata m ON m.asset_id = a.id \
             WHERE a.status IN ('active', 'processing') AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL \
             AND m.env_exif_v IS NOT NULL AND NOT EXISTS (SELECT 1 FROM asset_env e WHERE e.asset_id = a.id) \
             ORDER BY a.effective_time DESC NULLS LAST LIMIT %s ON CONFLICT (asset_id) DO NOTHING",
            crate::args![REGISTER_BATCH],
        )
        .await? as i64)
}

async fn housekeeping(conn: &Db) -> anyhow::Result<J> {
    let reset = conn
        .exec(
            "UPDATE asset_env e SET weather_id = NULL, weather_status = CASE WHEN a.capture_time IS NULL THEN 'no_datetime' ELSE 'pending' END, \
             wx_tries = 0, wx_next = now(), tz_status = NULL, local_time = NULL, hour_idx = NULL, temperature_c = NULL, precipitation_mm = NULL, \
             weather_cat = NULL, elevation_id = NULL, elevation_status = 'pending', el_tries = 0, el_next = now(), linked_at = NULL, \
             src_lat = m.gps_latitude, src_lon = m.gps_longitude, src_time = a.capture_time, updated_at = now() \
             FROM assets a JOIN asset_metadata m ON m.asset_id = a.id \
             WHERE e.asset_id = a.id AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL \
             AND (e.src_lat IS DISTINCT FROM m.gps_latitude OR e.src_lon IS DISTINCT FROM m.gps_longitude OR e.src_time IS DISTINCT FROM a.capture_time)",
            vec![],
        )
        .await?;
    let gone = conn
        .exec(
            "DELETE FROM asset_env e WHERE NOT EXISTS (SELECT 1 FROM asset_metadata m WHERE m.asset_id = e.asset_id AND m.gps_latitude IS NOT NULL)",
            vec![],
        )
        .await?;
    Ok(json!({"reset": reset, "removed": gone}))
}

// ---------------------------------------------------------------- 날씨

#[derive(Clone)]
struct Item {
    asset_id: Uuid,
    utc: Option<DateTime<Utc>>,
    local: NaiveDateTime,
    tz_status: &'static str,
    tries: i64,
    key: String,
    day: NaiveDate,
}

fn make_item(settings: &Settings, row: &tokio_postgres::Row) -> Option<Item> {
    let ctime = row.ots(3)?;
    let (lat, lon) = (row.f64(1), row.f64(2));
    let (tz, tz_min, tries) = (row.os(4), row.oi64(5), row.oi64(6).unwrap_or(0));
    let (local, status, utc) = if tz.as_deref() == Some("offset") && tz_min.is_some() {
        let off = FixedOffset::east_opt((tz_min.unwrap() * 60) as i32)?;
        (ctime.with_timezone(&off).naive_local(), "exif_offset", None)
    } else if tz.as_deref() == Some("utc") {
        let h = (lon / 15.0).round_ties_even() as i64;
        ((ctime + CDur::hours(h)).naive_utc(), "utc", Some(ctime))
    } else {
        // assumed: 기기 설정 시간대로 읽은 시각. 현지 시각이라고 가정할 뿐이다
        (ctime.with_timezone(&settings.tz()).naive_local(), "assumed_wallclock", None)
    };
    Some(Item {
        asset_id: row.uuid(0),
        utc,
        local,
        tz_status: status,
        tries,
        key: ed::loc_key(lat, lon, ed::WX_STEP),
        day: local.date(),
    })
}

/// asset_env 의 칸 몇 개를 바꾼다. 날씨·고도가 붙었으면 기록 상태를 알린다.
async fn set(conn: &Db, settings: &Settings, asset_id: Uuid, cols: Vec<(&'static str, Arg)>) -> anyhow::Result<()> {
    let names: Vec<String> = cols.iter().map(|(k, _)| format!("{k} = %({k})s")).collect();
    let linked = cols.iter().any(|(k, v)| {
        (*k == "weather_status" || *k == "elevation_status") && matches!(v, Arg::Str(s) if s == "linked")
    });
    let mut named = cols;
    named.push(("_id", asset_id.into()));
    conn.qn(&format!("UPDATE asset_env SET {}, updated_at = now() WHERE asset_id = %(_id)s", names.join(", ")), named).await?;
    if linked {
        crate::records_state::note_added(conn, asset_id, &settings.app_timezone).await;
    }
    Ok(())
}

fn naive_arg(t: NaiveDateTime) -> Arg {
    Arg::Str(t.format("%Y-%m-%dT%H:%M:%S%.f").to_string())
}

async fn retry_later(conn: &Db, settings: &Settings, it: &Item, status: &str, days: i64) -> anyhow::Result<()> {
    set(conn, settings, it.asset_id, vec![("weather_status", status.into()), ("wx_next", (Utc::now() + CDur::days(days)).into())]).await
}

async fn fail_item(conn: &Db, it: &Item) -> anyhow::Result<()> {
    let (tries, delay) = backoff(it.tries + 1);
    conn.exec(
        "UPDATE asset_env SET weather_status = 'error', wx_tries = %s, wx_next = now() + (%s::text)::interval, updated_at = now() WHERE asset_id = %s",
        crate::args![tries, delay, it.asset_id],
    )
    .await?;
    Ok(())
}

#[derive(Clone)]
struct Day {
    id: i64,
    status: String,
    hourly: J,
    off: Option<i64>,
}

async fn cached_days(conn: &Db, pairs: &HashSet<(String, NaiveDate)>) -> anyhow::Result<HashMap<(String, NaiveDate), Day>> {
    let mut out = HashMap::new();
    if pairs.is_empty() {
        return Ok(out);
    }
    let mut keys: Vec<String> = pairs.iter().map(|(k, _)| k.clone()).collect::<HashSet<_>>().into_iter().collect();
    keys.sort();
    let mut dates: Vec<String> = pairs.iter().map(|(_, d)| d.to_string()).collect::<HashSet<_>>().into_iter().collect();
    dates.sort();
    let rows = conn
        .q(
            "SELECT id, location_key, date_key, status, hourly, utc_offset_seconds FROM env_weather_day \
             WHERE provider = %s AND dataset = %s AND location_key = ANY(%s) AND date_key = ANY(%s::date[])",
            crate::args![ed::PROVIDER, ed::WX_DATASET, keys, dates],
        )
        .await?;
    for r in rows {
        let (k, d) = (r.s(1), r.odate(2));
        let Some(d) = d else { continue };
        if pairs.contains(&(k.clone(), d)) {
            out.insert((k, d), Day { id: r.i64(0), status: r.s(3), hourly: r.v(4).to_json(), off: r.oi64(5) });
        }
    }
    Ok(out)
}

fn ranges(dates: &[NaiveDate]) -> Vec<(NaiveDate, NaiveDate)> {
    let mut ds: Vec<NaiveDate> = dates.to_vec();
    ds.sort();
    ds.dedup();
    let mut out: Vec<(NaiveDate, NaiveDate)> = Vec::new();
    for d in ds {
        if let Some(last) = out.last_mut() {
            if (d - last.1).num_days() <= MAX_GAP_DAYS && (d - last.0).num_days() < MAX_SPAN_DAYS {
                last.1 = d;
                continue;
            }
        }
        out.push((d, d));
    }
    out
}

async fn store_days(conn: &Db, key: &str, res: &WeatherRes, start: NaiveDate, end: NaiveDate) -> anyhow::Result<HashMap<(String, NaiveDate), Day>> {
    let (la, lo) = ed::key_point(key).unwrap_or((0.0, 0.0));
    let mut out = HashMap::new();
    let mut d = start;
    while d <= end {
        let day = res.days.get(&d);
        let has = day
            .map(|(h, _)| {
                ["temperature_2m", "precipitation", "weather_code"]
                    .iter()
                    .any(|k| h.get(*k).and_then(|a| a.as_array()).map(|a| a.iter().any(|v| !v.is_null())).unwrap_or(false))
            })
            .unwrap_or(false);
        let status = if has { "available" } else { "no_data" };
        let hourly = if has { J::Object(day.unwrap().0.clone()) } else { json!({}) };
        let daily = if has { J::Object(day.unwrap().1.clone()) } else { json!({}) };
        let rid = conn
            .q1(
                "INSERT INTO env_weather_day (provider, dataset, location_key, date_key, latitude, longitude, timezone, utc_offset_seconds, \
                 status, hourly, daily, schema_version) VALUES (%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s) \
                 ON CONFLICT (provider, dataset, location_key, date_key) DO UPDATE SET timezone = EXCLUDED.timezone, \
                 utc_offset_seconds = EXCLUDED.utc_offset_seconds, status = EXCLUDED.status, hourly = EXCLUDED.hourly, daily = EXCLUDED.daily, \
                 fetched_at = now() RETURNING id",
                crate::args![ed::PROVIDER, ed::WX_DATASET, key, d, la, lo, res.timezone.clone(), res.off, status, hourly.clone(), daily, ed::SCHEMA_VERSION],
            )
            .await?
            .map(|r| r.i64(0))
            .unwrap_or(0);
        out.insert((key.to_string(), d), Day { id: rid, status: status.into(), hourly, off: res.off });
        d += CDur::days(1);
    }
    Ok(out)
}

enum Linked {
    Linked,
    NoData,
    Redate,
}

/// 받아 둔 하루 값에서 이 사진의 시각 값을 골라 연결한다
async fn link(conn: &Db, settings: &Settings, it: &mut Item, day: &Day) -> anyhow::Result<Linked> {
    let mut local = it.local;
    if let (Some(utc), Some(off)) = (it.utc, day.off) {
        local = (utc + CDur::seconds(off)).naive_utc();
        if local.date() != it.day {
            it.local = local;
            it.day = local.date();
            return Ok(Linked::Redate);
        }
        it.local = local;
    }
    let h = local.hour() as usize;
    if day.status != "available" {
        set(
            conn,
            settings,
            it.asset_id,
            vec![
                ("weather_status", "no_data".into()),
                ("weather_id", day.id.into()),
                ("tz_status", it.tz_status.into()),
                ("local_time", naive_arg(local)),
                ("hour_idx", (h as i64).into()),
                ("temperature_c", Arg::Null),
                ("precipitation_mm", Arg::Null),
                ("weather_cat", Arg::Null),
                ("linked_at", Utc::now().into()),
            ],
        )
        .await?;
        return Ok(Linked::NoData);
    }
    let at = |v: &str| -> J {
        match day.hourly.get(v).and_then(|a| a.as_array()) {
            Some(a) if a.len() == 24 => a[h].clone(),
            _ => J::Null,
        }
    };
    let (t, p, code) = (at("temperature_2m"), at("precipitation"), at("weather_code"));
    let (status, cat) = if t.is_null() && p.is_null() && code.is_null() {
        ("no_data", Arg::Null)
    } else {
        ("linked", Arg::from(ed::category(&code)))
    };
    set(
        conn,
        settings,
        it.asset_id,
        vec![
            ("weather_status", status.into()),
            ("weather_id", day.id.into()),
            ("wx_tries", 0i64.into()),
            ("tz_status", it.tz_status.into()),
            ("local_time", naive_arg(local)),
            ("hour_idx", (h as i64).into()),
            ("temperature_c", ed::num(&t).into()),
            ("precipitation_mm", ed::num(&p).into()),
            ("weather_cat", cat),
            ("linked_at", Utc::now().into()),
        ],
    )
    .await?;
    Ok(if status == "linked" { Linked::Linked } else { Linked::NoData })
}

async fn scan_weather(run: &mut Run<'_>) -> anyhow::Result<()> {
    let (conn, settings) = (run.conn, run.settings);
    let rows = conn
        .q(
            "SELECT e.asset_id, e.src_lat, e.src_lon, e.src_time, m.capture_tz, m.capture_tz_min, e.wx_tries \
             FROM asset_env e JOIN asset_metadata m ON m.asset_id = e.asset_id \
             WHERE e.weather_status IN ('pending', 'error', 'unsupported_date') AND e.wx_next <= now() \
             ORDER BY e.prio DESC, e.wx_next, e.src_time DESC NULLS LAST LIMIT %s",
            crate::args![BATCH_ROWS],
        )
        .await?;
    let today = Utc::now().date_naive();
    let mut todo: Vec<Item> = Vec::new();
    for row in &rows {
        match make_item(settings, row) {
            Some(it) => todo.push(it),
            None => set(conn, settings, row.uuid(0), vec![("weather_status", "no_datetime".into())]).await?,
        }
    }
    for _ in 0..2 {
        // 두 번째는 동영상의 현지 날짜가 추정과 다를 때만
        let mut pending: Vec<Item> = Vec::new();
        let mut keep = Vec::new();
        for it in todo {
            if it.day < ed::archive_first_day() {
                retry_later(conn, settings, &it, "unsupported_date", 3650).await?;
            } else if it.day > today - CDur::days(ed::ARCHIVE_LAG_DAYS) {
                retry_later(conn, settings, &it, "unsupported_date", ((it.day - today).num_days() + ed::ARCHIVE_LAG_DAYS + 1).max(1)).await?;
            } else {
                keep.push(it);
            }
        }
        let mut todo2 = keep;
        let pairs: HashSet<(String, NaiveDate)> = todo2.iter().map(|it| (it.key.clone(), it.day)).collect();
        let mut days = cached_days(conn, &pairs).await?;
        run.stats.cache_hits += todo2.iter().filter(|it| days.contains_key(&(it.key.clone(), it.day))).count() as i64;
        let mut failed: HashSet<(String, NaiveDate)> = HashSet::new();
        let mut skipped: HashSet<(String, NaiveDate)> = HashSet::new();
        let mut by_key: BTreeMap<String, Vec<NaiveDate>> = BTreeMap::new();
        for (k, d) in pairs.iter().filter(|p| !days.contains_key(*p)) {
            by_key.entry(k.clone()).or_default().push(*d);
        }
        for (k, dl) in &by_key {
            for (start, end) in ranges(dl) {
                let need: Vec<(String, NaiveDate)> = dl.iter().filter(|d| start <= **d && **d <= end).map(|d| (k.clone(), *d)).collect();
                if cooling().is_some() || !run.can_call().await? {
                    skipped.extend(need);
                    continue;
                }
                run.pace().await;
                let (la, lo) = ed::key_point(k).unwrap_or((0.0, 0.0));
                match run.provider.weather(la, lo, start, end).await {
                    Err(PErr::RateLimited) => {
                        run.stats.calls += 1;
                        run.stats.rate_limited += 1;
                        run.stat("weather", Inc { calls: 1, rate_limited: 1, ..Default::default() }).await?;
                        start_cooldown();
                        tracing::warn!("env weather rate limited; pausing {RATE_LIMIT_COOLDOWN_S}s");
                        skipped.extend(need);
                    }
                    Err(PErr::Other(e)) => {
                        run.stats.calls += 1;
                        run.stats.errors += 1;
                        run.stat("weather", Inc { calls: 1, errors: 1, ..Default::default() }).await?;
                        tracing::warn!("env weather request failed ({})", e.chars().take(40).collect::<String>());
                        failed.extend(need);
                    }
                    Ok(res) => {
                        run.stats.calls += 1;
                        run.stat("weather", Inc { calls: 1, ..Default::default() }).await?;
                        days.extend(store_days(conn, k, &res, start, end).await?);
                    }
                }
            }
        }
        for it in todo2.iter_mut() {
            let key = (it.key.clone(), it.day);
            if failed.contains(&key) {
                fail_item(conn, it).await?;
                continue;
            }
            if skipped.contains(&key) {
                continue;
            }
            let Some(day) = days.get(&key).cloned() else { continue };
            match link(conn, settings, it, &day).await? {
                Linked::Redate => pending.push(it.clone()),
                Linked::Linked => run.stats.weather_linked += 1,
                Linked::NoData => {}
            }
        }
        todo = pending;
        if todo.is_empty() || run.over() {
            break;
        }
    }
    run.stat("weather", Inc { linked: run.stats.weather_linked, cache_hits: run.stats.cache_hits, ..Default::default() }).await?;
    Ok(())
}

// ---------------------------------------------------------------- 지형 고도

async fn scan_elevation(run: &mut Run<'_>) -> anyhow::Result<()> {
    let (conn, settings) = (run.conn, run.settings);
    let rows = conn
        .q(
            "SELECT asset_id, src_lat, src_lon, el_tries FROM asset_env WHERE elevation_status IN ('pending', 'error') AND el_next <= now() \
             ORDER BY prio DESC, el_next, src_time DESC NULLS LAST LIMIT %s",
            crate::args![BATCH_ROWS],
        )
        .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let items: Vec<(Uuid, String, i64)> =
        rows.iter().map(|r| (r.uuid(0), ed::loc_key(r.f64(1), r.f64(2), ed::EL_STEP), r.oi64(3).unwrap_or(0))).collect();
    let mut keys: Vec<String> = items.iter().map(|(_, k, _)| k.clone()).collect::<HashSet<_>>().into_iter().collect();
    keys.sort();
    let mut cached: HashMap<String, (i64, String)> = HashMap::new();
    for r in conn
        .q(
            "SELECT id, location_key, status FROM env_elevation WHERE provider = %s AND dataset = %s AND location_key = ANY(%s)",
            crate::args![ed::PROVIDER, ed::EL_DATASET, keys.clone()],
        )
        .await?
    {
        cached.insert(r.s(1), (r.i64(0), r.s(2)));
    }
    let todo: Vec<String> = keys.iter().filter(|k| !cached.contains_key(*k)).cloned().collect();
    let todo_set: HashSet<String> = todo.iter().cloned().collect();
    let mut failed: HashSet<String> = HashSet::new();
    for chunk in todo.chunks(ELEVATION_BATCH) {
        if cooling().is_some() || !run.can_call().await? {
            continue;
        }
        run.pace().await;
        let pts: Vec<(f64, f64)> = chunk.iter().map(|k| ed::key_point(k).unwrap_or((0.0, 0.0))).collect();
        match run.provider.elevation(&pts).await {
            Err(PErr::RateLimited) => {
                run.stats.calls += 1;
                run.stats.rate_limited += 1;
                run.stat("elevation", Inc { calls: 1, rate_limited: 1, ..Default::default() }).await?;
                start_cooldown();
            }
            Err(PErr::Other(e)) => {
                run.stats.calls += 1;
                run.stats.errors += 1;
                run.stat("elevation", Inc { calls: 1, errors: 1, ..Default::default() }).await?;
                tracing::warn!("env elevation request failed ({})", e.chars().take(40).collect::<String>());
                failed.extend(chunk.iter().cloned());
            }
            Ok(vals) => {
                run.stats.calls += 1;
                run.stat("elevation", Inc { calls: 1, ..Default::default() }).await?;
                for (k, v) in chunk.iter().zip(vals) {
                    let (la, lo) = ed::key_point(k).unwrap_or((0.0, 0.0));
                    let st = if v.is_some() { "available" } else { "no_data" };
                    let rid = conn
                        .q1(
                            "INSERT INTO env_elevation (provider, dataset, location_key, latitude, longitude, elevation_m, status, schema_version) \
                             VALUES (%s,%s,%s,%s,%s,%s,%s,%s) ON CONFLICT (provider, dataset, location_key) DO UPDATE SET \
                             elevation_m = EXCLUDED.elevation_m, status = EXCLUDED.status, fetched_at = now() RETURNING id",
                            crate::args![ed::PROVIDER, ed::EL_DATASET, k.as_str(), la, lo, v, st, ed::SCHEMA_VERSION],
                        )
                        .await?
                        .map(|r| r.i64(0))
                        .unwrap_or(0);
                    cached.insert(k.clone(), (rid, st.to_string()));
                }
            }
        }
    }
    run.stats.cache_hits += items.iter().filter(|(_, k, _)| cached.contains_key(k) && !todo_set.contains(k)).count() as i64;
    let mut linked = 0;
    for (aid, k, tries) in &items {
        if failed.contains(k) {
            let (t, delay) = backoff(tries + 1);
            conn.exec(
                "UPDATE asset_env SET elevation_status = 'error', el_tries = %s, el_next = now() + (%s::text)::interval, updated_at = now() WHERE asset_id = %s",
                crate::args![t, delay, *aid],
            )
            .await?;
        } else if let Some((rid, st)) = cached.get(k) {
            let status = if st == "available" { "linked" } else { "no_data" };
            set(conn, settings, *aid, vec![("elevation_id", (*rid).into()), ("elevation_status", status.into()), ("el_tries", 0i64.into())]).await?;
            linked += 1;
        }
    }
    run.stats.elevation_linked = linked;
    run.stat("elevation", Inc { linked, ..Default::default() }).await?;
    Ok(())
}

// ---------------------------------------------------------------- 진입점

/// 스케줄러가 1분마다 부르는 한 번의 실행. 외부 요청이 꺼져 있으면 아무것도 하지 않는다.
pub async fn scan(conn: &Db, settings: &Settings, stop: &Stop, budget: f64) -> anyhow::Result<J> {
    if !settings.env_enabled {
        return Ok(json!({"enabled": false}));
    }
    let mut run = Run { conn, settings, provider: OpenMeteo::new(), stop, t0: Instant::now(), budget, last_call: None, stats: Stats::default() };
    let mut out = Map::new();
    out.insert("enabled".into(), json!(true));
    out.insert("exif_filled".into(), json!(backfill_exif(&run).await?));
    let due = LAST_HOUSEKEEPING.lock().unwrap().map(|t| t.elapsed().as_secs() > HOUSEKEEPING_EVERY_S).unwrap_or(true);
    if due {
        out.insert("housekeeping".into(), housekeeping(conn).await?);
        *LAST_HOUSEKEEPING.lock().unwrap() = Some(Instant::now());
    }
    out.insert("registered".into(), json!(register(&run).await?));
    if let Some(d) = cooling() {
        out.insert("cooldown_s".into(), json!(d.as_secs()));
        return Ok(J::Object(out));
    }
    if !run.over() {
        scan_weather(&mut run).await?;
    }
    if !run.over() {
        scan_elevation(&mut run).await?;
    }
    let s = &run.stats;
    for (k, v) in [
        ("calls", s.calls),
        ("errors", s.errors),
        ("rate_limited", s.rate_limited),
        ("cache_hits", s.cache_hits),
        ("weather_linked", s.weather_linked),
        ("elevation_linked", s.elevation_linked),
    ] {
        out.insert(k.into(), json!(v));
    }
    out.insert("calls_today".into(), json!(run.today_calls().await?));
    Ok(J::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_backoff() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let r = ranges(&[d("2024-01-01"), d("2024-01-03"), d("2024-01-10"), d("2024-01-02")]);
        assert_eq!(r, vec![(d("2024-01-01"), d("2024-01-03")), (d("2024-01-10"), d("2024-01-10"))]);
        assert_eq!(backoff(1).1, "300 seconds");
        assert_eq!(backoff(2).1, "1200 seconds");
        assert_eq!(backoff(5).1, "2592000 seconds");
    }
}
