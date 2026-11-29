//! 촬영 당시 환경 데이터(날씨·고도)의 공용 규칙 (예전 app/envdata.py). 외부 요청은 worker 만 한다.
use chrono::NaiveDate;
use serde_json::Value as J;

use crate::args;
use crate::db::{Db, DbError};

pub const PROVIDER: &str = "open-meteo";
pub const WX_DATASET: &str = "archive:best_match";
pub const EL_DATASET: &str = "elevation:default";
pub const SCHEMA_VERSION: i64 = 1;
pub const WX_STEP: i32 = 1;
pub const EL_STEP: i32 = 3;
pub const ARCHIVE_LAG_DAYS: i64 = 6;

pub fn archive_first_day() -> NaiveDate {
    NaiveDate::from_ymd_opt(1940, 1, 1).unwrap()
}

pub const HOURLY_VARS: [&str; 6] =
    ["temperature_2m", "precipitation", "weather_code", "cloud_cover", "relative_humidity_2m", "wind_speed_10m"];
pub const DAILY_VARS: [&str; 4] = ["temperature_2m_max", "temperature_2m_min", "precipitation_sum", "weather_code"];
pub const EL_MIN: f64 = -500.0;
pub const EL_MAX: f64 = 9000.0;

pub fn range(name: &str) -> (f64, f64) {
    match name {
        "temperature_2m" | "temperature_2m_max" | "temperature_2m_min" => (-90.0, 60.0),
        "precipitation" => (0.0, 500.0),
        "weather_code" => (0.0, 99.0),
        "cloud_cover" | "relative_humidity_2m" => (0.0, 100.0),
        "wind_speed_10m" => (0.0, 500.0),
        "precipitation_sum" => (0.0, 2000.0),
        _ => (f64::NEG_INFINITY, f64::INFINITY),
    }
}

pub const CATEGORIES: [&str; 10] =
    ["clear", "partly_cloudy", "cloudy", "fog", "rain", "showers", "snow", "thunderstorm", "other", "unknown"];

pub fn label_ko(c: &str) -> &'static str {
    match c {
        "clear" => "맑음",
        "partly_cloudy" => "구름 조금",
        "cloudy" => "흐림",
        "fog" => "안개",
        "rain" => "비",
        "showers" => "소나기",
        "snow" => "눈",
        "thunderstorm" => "뇌우",
        "other" => "기타",
        _ => "알 수 없음",
    }
}

/// JSON 숫자(불 제외)만 f64 로
pub fn num(v: &J) -> Option<f64> {
    match v {
        J::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        _ => None,
    }
}

pub fn category_f(code: Option<f64>) -> &'static str {
    let Some(code) = code.filter(|c| c.is_finite()) else { return "unknown" };
    let c = code.trunc() as i64;
    match c {
        0 | 1 => "clear",
        2 => "partly_cloudy",
        3 => "cloudy",
        45 | 48 => "fog",
        51..=67 => "rain",
        71..=77 | 85 | 86 => "snow",
        80..=82 => "showers",
        95..=99 => "thunderstorm",
        _ => "other",
    }
}

pub fn category(code: &J) -> &'static str {
    category_f(num(code))
}

/// 공급자 값 하나를 검사한다. 숫자가 아니거나 범위 밖이면 None.
pub fn clean(name: &str, v: &J) -> Option<J> {
    let f = num(v)?;
    let (lo, hi) = range(name);
    if lo <= f && f <= hi {
        Some(v.clone())
    } else {
        None
    }
}

pub fn clean_elevation(v: &J) -> Option<f64> {
    let f = num(v)?;
    if (EL_MIN..=EL_MAX).contains(&f) {
        Some(f)
    } else {
        None
    }
}

pub fn loc_key(lat: f64, lon: f64, digits: i32) -> String {
    let la = crate::util::round_to(lat, digits) + 0.0;
    let lo = crate::util::round_to(lon, digits) + 0.0;
    let fix = |v: f64| {
        let s = format!("{:.*}", digits as usize, v);
        if s.starts_with("-") && s[1..].chars().all(|c| c == '0' || c == '.') {
            s[1..].to_string()
        } else {
            s
        }
    };
    format!("{},{}", fix(la), fix(lo))
}

pub fn key_point(key: &str) -> Option<(f64, f64)> {
    let (a, b) = key.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

pub async fn ensure_rows(conn: &Db, asset_id: uuid::Uuid, prio: bool) -> Result<(), DbError> {
    conn.exec(
        "INSERT INTO asset_env (asset_id, src_lat, src_lon, src_time, weather_status, elevation_status, prio) \
         SELECT a.id, m.gps_latitude, m.gps_longitude, a.capture_time, \
         CASE WHEN a.capture_time IS NULL THEN 'no_datetime' ELSE 'pending' END, 'pending', %s \
         FROM assets a JOIN asset_metadata m ON m.asset_id = a.id \
         WHERE a.id = %s AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL AND m.env_exif_v IS NOT NULL \
         ON CONFLICT (asset_id) DO NOTHING",
        args![if prio { 1 } else { 0 }, asset_id],
    )
    .await?;
    if prio {
        conn.exec(
            "UPDATE asset_env SET prio = 1, wx_next = LEAST(wx_next, now()), el_next = LEAST(el_next, now()) \
             WHERE asset_id = %s AND prio = 0 AND (weather_status = 'pending' OR elevation_status = 'pending')",
            args![asset_id],
        )
        .await?;
    }
    Ok(())
}
