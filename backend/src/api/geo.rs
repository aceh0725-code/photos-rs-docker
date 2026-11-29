//! 정복 지도의 도시 경계 (예전 api/geo.py). 파일은 worker 가 받아 GEO_DIR 에 두고, api 는 읽기만 한다.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use axum::body::Body;
use axum::extract::Path;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Map, Value as J};

use crate::jobs::{self, Enq};
use crate::web::*;

const FAIL_RETRY_SECONDS: f64 = 24.0 * 3600.0;
const RUN_RETRY_SECONDS: f64 = 3600.0;
const MAX_PER_REQUEST: usize = 20;

pub fn routes() -> Router {
    Router::new()
        .route("/api/geo/packs", get(packs))
        .route("/api/geo/pack/{iso}", get(pack))
        .route("/api/geo/fetch", post(fetch))
}

pub fn iso_ok(s: &str) -> bool {
    s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase())
}

/// 나라별 상태 파일(`_<ISO3>.status`)을 모은다
pub fn read_status(geo_dir: &str) -> Map<String, J> {
    let mut out = Map::new();
    let Ok(rd) = std::fs::read_dir(geo_dir) else { return out };
    let mut names: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for name in names {
        if name.starts_with('_') && name.ends_with(".status") && name.len() == 11 && iso_ok(&name[1..4]) {
            if let Ok(b) = std::fs::read(std::path::Path::new(geo_dir).join(&name)) {
                if let Ok(J::Object(v)) = serde_json::from_slice::<J>(&b) {
                    out.insert(name[1..4].to_string(), J::Object(v));
                }
            }
        }
    }
    out
}

fn pack_list(geo_dir: &str) -> Vec<J> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(geo_dir) else { return out };
    let mut names: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for name in names {
        if let Some(iso) = name.strip_suffix(".json") {
            if iso_ok(iso) {
                if let Ok(m) = std::fs::metadata(std::path::Path::new(geo_dir).join(&name)) {
                    out.push(json!({"iso": iso, "bytes": m.len()}));
                }
            }
        }
    }
    out
}

static KNOWN: LazyLock<Mutex<HashMap<String, HashSet<String>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// 앱에 들어 있는 나라 경계 파일(maps/countries.json)에 있는 나라 코드만 받을 수 있다
fn known_isos(web_dist: &str) -> HashSet<String> {
    let mut k = KNOWN.lock().unwrap();
    if let Some(v) = k.get(web_dist) {
        return v.clone();
    }
    let mut ids = HashSet::new();
    if let Ok(b) = std::fs::read(std::path::Path::new(web_dist).join("maps").join("countries.json")) {
        if let Ok(v) = serde_json::from_slice::<J>(&b) {
            if let Some(fs) = v.get("features").and_then(|f| f.as_array()) {
                for x in fs {
                    if let Some(id) = x.get("properties").and_then(|p| p.get("id")).and_then(|i| i.as_str()) {
                        if iso_ok(id) {
                            ids.insert(id.to_string());
                        }
                    }
                }
            }
        }
    }
    k.insert(web_dist.to_string(), ids.clone());
    ids
}

async fn packs(ctx: Ctx) -> ApiResult {
    {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?;
    }
    let d = &ctx.st.settings.geo_dir;
    Ok(json_with(&json!({"packs": pack_list(d), "status": read_status(d), "can_fetch": true}), &[("Cache-Control", "private, no-store")]))
}

async fn pack(Path(iso): Path<String>, ctx: Ctx) -> ApiResult {
    if !iso_ok(&iso) {
        return Err(ApiError::not_found());
    }
    {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?;
    }
    let path = std::path::Path::new(&ctx.st.settings.geo_dir).join(format!("{iso}.json"));
    let Ok(data) = tokio::fs::read(&path).await else { return Err(ApiError::not_found()) };
    Ok(Response::builder()
        .status(200)
        .header("Content-Type", "application/json")
        .header("Content-Length", data.len())
        .header("Cache-Control", "private, max-age=3600")
        .body(Body::from(data))
        .unwrap())
}

/// 로그인한 사용자가 도시 경계가 없는 나라를 발견하면 자동으로 요청한다
async fn fetch(ctx: Ctx, body: Bytes) -> ApiResult {
    let v = parse_json_body(&body)?;
    let o = body_obj(&v)?;
    let isos: Vec<String> = match o.get("isos") {
        None | Some(J::Null) => vec![],
        Some(J::Array(a)) => {
            let mut out = Vec::new();
            for x in a {
                out.push(x.as_str().ok_or_else(|| ApiError::unprocessable("isos: must be strings"))?.to_string());
            }
            out
        }
        _ => return Err(ApiError::unprocessable("isos: must be a list")),
    };
    ctx.check_csrf()?;
    let st = &ctx.st.settings;
    let conn = ctx.db().await?;
    ctx.require_session(&conn).await?;
    let mut want: Vec<String> = Vec::new();
    for i in isos {
        let u = i.to_uppercase();
        if !want.contains(&u) {
            want.push(u);
        }
    }
    if want.is_empty() || want.len() > MAX_PER_REQUEST || want.iter().any(|i| !iso_ok(i)) {
        return Err(ApiError::new(422, "bad iso"));
    }
    let known: HashSet<String> = if st.web_dist.is_empty() { want.iter().cloned().collect() } else { known_isos(&st.web_dist) };
    let have: HashSet<String> = pack_list(&st.geo_dir).iter().filter_map(|p| p["iso"].as_str().map(|s| s.to_string())).collect();
    let status = read_status(&st.geo_dir);
    let now = crate::util::now_f64();
    let mut queued = Vec::new();
    let mut skipped = Vec::new();
    for iso in want {
        let s = status.get(&iso).cloned().unwrap_or(J::Null);
        let t = match s.get("t") {
            Some(J::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(J::String(x)) => x.parse().unwrap_or(0.0),
            _ => 0.0,
        };
        let age = now - t;
        let state = s.get("state").and_then(|x| x.as_str()).unwrap_or("");
        if !known.contains(&iso) || have.contains(&iso) || (state == "fail" && age < FAIL_RETRY_SECONDS) || (state == "run" && age < RUN_RETRY_SECONDS) {
            skipped.push(iso);
            continue;
        }
        jobs::enqueue(&conn, "geo_fetch", &format!("geo_fetch:{iso}"), json!({"iso": iso}), Enq { priority: -5, ..Default::default() }).await?;
        queued.push(iso);
    }
    Ok(json_status(202, &json!({"queued": queued, "skipped": skipped})))
}
