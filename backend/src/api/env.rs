//! 사진 한 장의 촬영 당시 환경 (예전 api/env.py). 여기서는 외부에 요청하지 않는다: worker 가 미리 받아 둔 값만 돌려주고,
//! 아직 없으면 loading 으로 답하면서 worker 가 먼저 받게 표시만 한다.
use axum::extract::Path;
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value as J};

use super::media;
use crate::db::{RowExt, Val};
use crate::envdata as ed;
use crate::util::py_isoformat;
use crate::web::*;

const ATTRIBUTION: &str = "날씨: Open-Meteo.com Historical Weather API (CC BY 4.0, 재분석 자료). 지형 고도: Open-Meteo Elevation API (Copernicus DEM 기반).";

fn wx_status(s: &str) -> &'static str {
    match s {
        "linked" => "available",
        "no_data" => "no_data",
        "unsupported_date" => "unsupported_date",
        "error" => "error",
        "no_datetime" => "no_datetime",
        _ => "loading",
    }
}

fn el_status(s: &str) -> &'static str {
    match s {
        "linked" => "available",
        "no_data" => "no_data",
        "error" => "error",
        _ => "loading",
    }
}

fn tz_note(s: &str) -> J {
    match s {
        "exif_offset" => J::String("사진에 적힌 시간대(UTC 차이)로 현지 시각을 계산했습니다.".into()),
        "utc" => J::String("동영상 시각(UTC)을 그 위치의 시간대로 바꿔 계산했습니다.".into()),
        "assumed_wallclock" => J::String("사진에 시간대가 없어 적힌 시각을 현지 시각으로 보았습니다 (추정).".into()),
        _ => J::Null,
    }
}

pub fn routes() -> Router {
    Router::new().route("/api/assets/{asset_id}/environment", get(environment))
}

async fn environment(Path(asset_id): Path<String>, ctx: Ctx) -> ApiResult {
    run(&ctx, &asset_id, true).await
}

/// 앨범 경로에서 멤버십/소속을 확인한 요청용. DSM ACL은 다시 보지 않는다.
pub async fn album_environment(ctx: &Ctx, asset_id: &str) -> ApiResult {
    run(ctx, asset_id, false).await
}

fn iso_opt(v: Option<chrono::DateTime<chrono::Utc>>) -> J {
    v.map(|t| J::String(py_isoformat(&t))).unwrap_or(J::Null)
}

async fn run(ctx: &Ctx, asset_id: &str, check_folder: bool) -> ApiResult {
    let st = &ctx.st;
    let enabled = st.settings.env_enabled;
    let Some(aid) = parse_uuid_lenient(asset_id) else { return Err(ApiError::not_found()) };
    let (row, allowed) = {
        let conn = ctx.db().await?;
        let session = ctx.require_session(&conn).await?;
        let row = conn
            .q1(
                "SELECT a.folder_id, a.status, a.capture_time, m.gps_latitude, m.gps_longitude, m.gps_altitude_m, m.gps_altitude_ref, \
                 m.env_exif_v, e.asset_id, e.weather_status, e.tz_status, e.local_time, e.temperature_c, e.precipitation_mm, e.weather_cat, \
                 e.elevation_status, w.hourly, w.daily, w.fetched_at, w.timezone, w.location_key, el.elevation_m, el.location_key, el.fetched_at, \
                 e.hour_idx, e.wx_next \
                 FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id LEFT JOIN asset_env e ON e.asset_id = a.id \
                 LEFT JOIN env_weather_day w ON w.id = e.weather_id LEFT JOIN env_elevation el ON el.id = e.elevation_id WHERE a.id = %s",
                crate::args![aid],
            )
            .await?;
        let Some(row) = row else { return Err(ApiError::not_found()) };
        if !crate::stream::VISIBLE_STATUSES.contains(&row.s(1).as_str()) {
            return Err(ApiError::not_found());
        }
        let allowed = if check_folder { media::folder_allowed(ctx, &conn, &session, row.i64(0)).await? } else { true };
        (row, allowed)
    };
    if !allowed {
        return Err(media::not_found_for(ctx, media::NORMAL).await);
    }
    let ctime = row.ots(2);
    let has_loc = row.v(3) != Val::Null && row.v(4) != Val::Null;
    let exif_v = row.v(7);
    let mut env_id = row.ouuid(8);
    let mut wx_st = row.os(9);
    let tz_status = row.os(10);
    let local_time = row.ots(11);
    let mut el_st = row.os(15);
    let hourly = row.v(16).to_json();
    let daily = row.v(17).to_json();
    if has_loc && enabled && env_id.is_none() && exif_v != Val::Null {
        let conn = ctx.db().await?;
        ed::ensure_rows(&conn, aid, true).await?;
        if let Some(r2) = conn.q1("SELECT weather_status, elevation_status FROM asset_env WHERE asset_id = %s", crate::args![aid]).await? {
            wx_st = r2.os(0);
            el_st = r2.os(1);
            env_id = Some(aid);
        }
    } else if has_loc
        && enabled
        && env_id.is_some()
        && (matches!(wx_st.as_deref(), Some("pending") | Some("error")) || matches!(el_st.as_deref(), Some("pending") | Some("error")))
    {
        let conn = ctx.db().await?;
        ed::ensure_rows(&conn, aid, true).await?;
    }

    // --- 날씨
    let weather = if !has_loc {
        json!({"status": "no_location"})
    } else if !enabled {
        json!({"status": "unsupported", "reason": "disabled"})
    } else if ctime.is_none() {
        json!({"status": "no_datetime"})
    } else if env_id.is_none() {
        json!({"status": "loading"})
    } else {
        let s = wx_status(wx_st.as_deref().unwrap_or("pending"));
        let mut w = json!({"status": s});
        if s == "available" {
            let h = row.oi64(24).filter(|h| (0..24).contains(h));
            let at = |name: &str| -> J {
                match (h, hourly.get(name)) {
                    (Some(h), Some(J::Array(a))) if a.len() == 24 => a[h as usize].clone(),
                    _ => J::Null,
                }
            };
            let cat = row.os(14);
            let dget = |k: &str| daily.get(k).cloned().unwrap_or(J::Null);
            let dcode = dget("weather_code");
            let o = w.as_object_mut().unwrap();
            o.insert(
                "summary".into(),
                json!({"category": cat, "label": ed::label_ko(cat.as_deref().unwrap_or("unknown")), "temperature_c": row.v(12).to_json(),
                       "precipitation_mm": row.v(13).to_json(), "cloud_cover_pct": at("cloud_cover"), "humidity_pct": at("relative_humidity_2m"),
                       "wind_speed_kmh": at("wind_speed_10m")}),
            );
            o.insert(
                "daily".into(),
                json!({"temperature_max_c": dget("temperature_2m_max"), "temperature_min_c": dget("temperature_2m_min"),
                       "precipitation_sum_mm": dget("precipitation_sum"),
                       "category": if dcode.is_null() { J::Null } else { J::String(ed::category(&dcode).into()) }}),
            );
            let tzs = tz_status.clone().unwrap_or_default();
            o.insert(
                "time".into(),
                json!({"local": local_time.map(|t| t.format("%Y-%m-%dT%H:%M").to_string()), "basis": tz_status,
                       "confirmed": tzs == "exif_offset", "note": tz_note(&tzs), "timezone": row.v(19).to_json()}),
            );
            o.insert("place".into(), json!({"cell_key": row.v(20).to_json(), "cell_deg": 0.1}));
            o.insert(
                "source".into(),
                json!({"provider": "Open-Meteo", "dataset": "Historical Weather API", "kind": "reanalysis",
                       "note": "관측소의 실제 측정값이 아니라 격자 기반 재분석 자료이며, 사진 위치 주변 약 10 km 칸의 값입니다.",
                       "fetched_at": iso_opt(row.ots(18))}),
            );
        } else if s == "unsupported_date" {
            w["retry_after"] = iso_opt(row.ots(25));
            w["note"] = J::String("이 날짜의 과거 자료가 아직 준비되지 않았거나 지원 범위 밖입니다.".into());
        } else if s == "error" {
            w["note"] = J::String("날씨를 받지 못했습니다. 잠시 뒤 다시 시도합니다.".into());
        }
        w
    };

    // --- 고도: 사진에 적힌 값과 외부 지형 값은 따로 둔다
    let alt = row.v(5);
    let exif_alt = if !has_loc {
        json!({"status": "no_location"})
    } else if exif_v == Val::Null {
        json!({"status": "loading"})
    } else if alt == Val::Null {
        json!({"status": "no_data"})
    } else {
        json!({"status": "available", "value_m": alt.to_json(),
               "reference": if row.oi64(6) == Some(1) { "below_sea_level" } else { "above_sea_level" },
               "source": "사진 파일(EXIF)에 기록된 GPS 고도"})
    };
    let terrain = if !has_loc {
        json!({"status": "no_location"})
    } else if !enabled {
        json!({"status": "unsupported", "reason": "disabled"})
    } else if env_id.is_none() {
        json!({"status": "loading"})
    } else {
        let s = el_status(el_st.as_deref().unwrap_or("pending"));
        let mut t = json!({"status": s});
        if s == "available" {
            let o = t.as_object_mut().unwrap();
            o.insert("value_m".into(), row.v(21).to_json());
            o.insert("place".into(), json!({"cell_key": row.v(22).to_json(), "cell_deg": 0.001}));
            o.insert(
                "source".into(),
                json!({"provider": "Open-Meteo", "dataset": "Elevation API (Copernicus DEM)", "kind": "terrain_model",
                       "note": "촬영자가 서 있던 높이가 아니라 그 위치 지형의 해발 고도입니다.", "fetched_at": iso_opt(row.ots(23))}),
            );
        }
        t
    };
    let loading = [&weather, &terrain, &exif_alt].iter().any(|x| x["status"] == "loading");
    let mut body = json!({"weather": weather, "altitude": {"exif": exif_alt, "terrain": terrain}, "attribution": ATTRIBUTION, "enabled": enabled});
    if loading && enabled {
        if let Ok(conn) = ctx.db().await {
            if let Ok(Some(c)) = conn
                .q1(
                    "SELECT COALESCE(sum(calls), 0), COALESCE(sum(rate_limited), 0), COALESCE(sum(errors), 0) \
                     FROM env_call_stat WHERE day = (now() AT TIME ZONE 'UTC')::date",
                    vec![],
                )
                .await
            {
                body["collector"] = json!({"calls_today": c.i64(0), "rate_limited_today": c.i64(1), "errors_today": c.i64(2)});
            }
        }
    }
    Ok(json_with(&body, &[("Cache-Control", if loading { "private, no-store" } else { "private, max-age=300" })]))
}
