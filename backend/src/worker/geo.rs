//! 도시 경계 내려받기 (관리자가 화면에서 요청하면 worker 가 한 번 받아 둔다).
//!
//! 자료: geoBoundaries gbOpen (CC BY 4.0). 나라별 ADM2(없으면 ADM1, ADM0)의 단순화본을 받아 좌표를 더 줄여
//! `GEO_DIR/<ISO3>.json` 으로 저장한다. 받을 수 있는 주소는 geoBoundaries 와 GitHub 로 고정한다.
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Map, Value as J};

use crate::config::Settings;

const API: &str = "https://www.geoboundaries.org/api/current/gbOpen";
const ALLOWED_HOSTS: &[&str] = &[
    "www.geoboundaries.org",
    "geoboundaries.org",
    "raw.githubusercontent.com",
    "media.githubusercontent.com",
    "github.com",
    "objects.githubusercontent.com",
];
const MAX_BYTES: usize = 120 * 1024 * 1024;
const TOL: f64 = 0.004;
const DECIMALS: i32 = 3;
const MIN_AREA: f64 = 2e-5;

type Pt = (f64, f64);

fn rdp(pts: Vec<Pt>, tol: f64) -> Vec<Pt> {
    let n = pts.len();
    if n < 3 {
        return pts;
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    let t2 = tol * tol;
    while let Some((a, b)) = stack.pop() {
        let (ax, ay) = pts[a];
        let (bx, by) = pts[b];
        let (dx, dy) = (bx - ax, by - ay);
        let den = dx * dx + dy * dy;
        let (mut best, mut bi) = (-1.0f64, usize::MAX);
        for (i, &(px, py)) in pts.iter().enumerate().take(b).skip(a + 1) {
            let d = if den == 0.0 {
                (px - ax).powi(2) + (py - ay).powi(2)
            } else {
                let u = (((px - ax) * dx + (py - ay) * dy) / den).clamp(0.0, 1.0);
                (px - ax - u * dx).powi(2) + (py - ay - u * dy).powi(2)
            };
            if d > best {
                best = d;
                bi = i;
            }
        }
        if best > t2 {
            keep[bi] = true;
            stack.push((a, bi));
            stack.push((bi, b));
        }
    }
    pts.into_iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p).collect()
}

fn area(ring: &[Pt]) -> f64 {
    let mut s = 0.0;
    for i in 0..ring.len().saturating_sub(1) {
        s += ring[i].0 * ring[i + 1].1 - ring[i + 1].0 * ring[i].1;
    }
    s.abs() / 2.0
}

/// 파이썬 round() 처럼 반올림 (짝수 맞춤은 좌표에선 차이가 거의 없어 일반 반올림을 쓴다)
fn round_to(x: f64, nd: i32) -> f64 {
    let m = 10f64.powi(nd);
    (x * m).round() / m
}

fn ring(r: &J, tol: f64, nd: i32) -> Option<Vec<Pt>> {
    let mut pts: Vec<Pt> = r
        .as_array()?
        .iter()
        .filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))
        .collect();
    if pts.len() > 3 && pts[0] == pts[pts.len() - 1] {
        pts.pop();
    }
    let pts = rdp(pts, tol);
    let mut out: Vec<Pt> = Vec::new();
    for (x, y) in pts {
        let q = (round_to(x, nd), round_to(y, nd));
        if out.last() != Some(&q) {
            out.push(q);
        }
    }
    if out.len() < 3 {
        return None;
    }
    out.push(out[0]);
    Some(out)
}

fn polys(geom: &J) -> Vec<J> {
    match geom.get("type").and_then(|t| t.as_str()) {
        Some("Polygon") => geom.get("coordinates").map(|c| vec![c.clone()]).unwrap_or_default(),
        Some("MultiPolygon") => geom.get("coordinates").and_then(|c| c.as_array()).cloned().unwrap_or_default(),
        _ => vec![],
    }
}

fn ring_json(r: &[Pt]) -> J {
    J::Array(r.iter().map(|(x, y)| json!([x, y])).collect())
}

fn prop_str(p: &J, k: &str) -> Option<String> {
    match p.get(k)? {
        J::Null => None,
        J::String(s) if s.is_empty() => None,
        J::String(s) => Some(s.clone()),
        J::Bool(false) => None,
        J::Number(n) if n.as_f64() == Some(0.0) => None,
        v => Some(v.to_string()),
    }
}

/// geoBoundaries GeoJSON -> 작은 FeatureCollection (properties: id, n)
pub fn simplify_collection(fc: &J, tol: f64, nd: i32) -> J {
    let mut feats: Vec<J> = Vec::new();
    let empty = vec![];
    for f in fc.get("features").and_then(|v| v.as_array()).unwrap_or(&empty) {
        let p = f.get("properties").cloned().unwrap_or(J::Null);
        let src = polys(f.get("geometry").unwrap_or(&J::Null));
        let (mut minx, mut maxx, mut miny, mut maxy) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        let mut any = false;
        for poly in &src {
            if let Some(outer) = poly.get(0).and_then(|o| o.as_array()) {
                for q in outer {
                    if let (Some(x), Some(y)) = (q.get(0).and_then(|v| v.as_f64()), q.get(1).and_then(|v| v.as_f64())) {
                        any = true;
                        minx = minx.min(x);
                        maxx = maxx.max(x);
                        miny = miny.min(y);
                        maxy = maxy.max(y);
                    }
                }
            }
        }
        let span = if any { (maxx - minx).max(maxy - miny) } else { 0.0 };
        let t = if span > 0.0 { tol.min(span / 40.0) } else { tol };
        let mut big: Vec<(Vec<Vec<Pt>>, f64)> = Vec::new();
        let mut small: Vec<(Vec<Vec<Pt>>, f64)> = Vec::new();
        for poly in &src {
            let rings = poly.as_array().cloned().unwrap_or_default();
            let Some(outer) = rings.first().and_then(|r| ring(r, t, nd)) else { continue };
            let holes: Vec<Vec<Pt>> = rings[1..].iter().filter_map(|r| ring(r, t, nd)).filter(|h| area(h) >= MIN_AREA).collect();
            let a = area(&outer);
            let mut all = vec![outer];
            all.extend(holes);
            if a >= MIN_AREA { big.push((all, a)) } else { small.push((all, a)) }
        }
        if big.is_empty() && !small.is_empty() && span >= 0.01 {
            let mut bi = 0;
            for (i, s) in small.iter().enumerate() {
                if s.1 > small[bi].1 {
                    bi = i;
                }
            }
            big.push(small.swap_remove(bi));
        }
        if big.is_empty() {
            continue;
        }
        let pj: Vec<J> = big.iter().map(|(rs, _)| J::Array(rs.iter().map(|r| ring_json(r)).collect())).collect();
        let geom = if pj.len() == 1 {
            json!({"type": "Polygon", "coordinates": pj[0]})
        } else {
            json!({"type": "MultiPolygon", "coordinates": pj})
        };
        let id = prop_str(&p, "shapeID").or_else(|| prop_str(&p, "shapeISO")).unwrap_or_else(|| feats.len().to_string());
        let n = prop_str(&p, "shapeName").unwrap_or_default();
        feats.push(json!({"type": "Feature", "properties": {"id": id, "n": n}, "geometry": geom}));
    }
    json!({"type": "FeatureCollection", "features": feats})
}

fn check_url(u: &str) -> anyhow::Result<()> {
    let p = url::Url::parse(u)?;
    if p.scheme() != "https" || !ALLOWED_HOSTS.contains(&p.host_str().unwrap_or("")) {
        anyhow::bail!("host not allowed");
    }
    Ok(())
}

async fn get(client: &reqwest::Client, u: &str, limit: usize, timeout: u64) -> anyhow::Result<Vec<u8>> {
    check_url(u)?;
    let mut r = client.get(u).timeout(Duration::from_secs(timeout)).send().await?;
    check_url(r.url().as_str())?; // 리디렉션 뒤의 주소도 허용 목록 안이어야 한다
    if !r.status().is_success() {
        anyhow::bail!("HTTPError {}", r.status().as_u16());
    }
    let mut data = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        data.extend_from_slice(&chunk);
        if data.len() > limit {
            anyhow::bail!("too large");
        }
    }
    Ok(data)
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut tmp = tempfile::Builder::new().prefix(".geo-").tempfile_in(dir)?;
    tmp.write_all(data)?;
    std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o644))?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn set_status(geo_dir: &str, iso: &str, state: &str, msg: &str) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let msg: String = msg.chars().take(80).collect();
    let body = json!({"state": state, "msg": msg, "t": now});
    let _ = write_atomic(&Path::new(geo_dir).join(format!("_{iso}.status")), body.to_string().as_bytes());
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("gallery-geo/1")
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() > 10 || check_url(a.url().as_str()).is_err() { a.stop() } else { a.follow() }
        }))
        .build()
        .unwrap_or_default()
}

/// 한 나라를 받아 저장한다. ADM2 가 없으면 ADM1, 그것도 없으면 ADM0.
pub async fn fetch_country(geo_dir: &str, iso: &str) -> anyhow::Result<(String, usize)> {
    if !crate::api::geo::iso_ok(iso) {
        anyhow::bail!("bad iso");
    }
    std::fs::create_dir_all(geo_dir)?;
    set_status(geo_dir, iso, "run", "");
    let c = client();
    let mut last = "no data".to_string();
    for lvl in ["ADM2", "ADM1", "ADM0"] {
        let r: anyhow::Result<J> = async {
            let meta: J = serde_json::from_slice(&get(&c, &format!("{API}/{iso}/{lvl}/"), 1 << 20, 30).await?)?;
            let u = meta
                .get("simplifiedGeometryGeoJSON")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| meta.get("gjDownloadURL").and_then(|v| v.as_str()).filter(|s| !s.is_empty()));
            let Some(u) = u else { return Ok(J::Null) };
            let raw = get(&c, u, MAX_BYTES, 60).await?;
            let fc: J = serde_json::from_slice(&raw)?;
            Ok(tokio::task::spawn_blocking(move || simplify_collection(&fc, TOL, DECIMALS)).await?)
        }
        .await;
        let mut fc = match r {
            Ok(J::Null) => {
                last = format!("{lvl} no url");
                continue;
            }
            Ok(v) => v,
            Err(e) => {
                last = format!("{lvl} {e}");
                tracing::info!("geo {iso} {lvl}: {last}");
                continue;
            }
        };
        let n = fc["features"].as_array().map(|a| a.len()).unwrap_or(0);
        if n == 0 {
            last = format!("{lvl} empty");
            continue;
        }
        if let J::Object(m) = &mut fc {
            let mut meta = Map::new();
            meta.insert("iso".into(), json!(iso));
            meta.insert("level".into(), json!(lvl));
            meta.insert("source".into(), json!("geoBoundaries gbOpen (CC BY 4.0)"));
            m.insert("meta".into(), J::Object(meta));
        }
        write_atomic(&Path::new(geo_dir).join(format!("{iso}.json")), serde_json::to_string(&fc)?.as_bytes())?;
        set_status(geo_dir, iso, "ok", lvl);
        tracing::info!("geo {iso} {lvl}: {n} features");
        return Ok((lvl.to_string(), n));
    }
    set_status(geo_dir, iso, "fail", &last);
    anyhow::bail!(last)
}

pub async fn run(settings: &Settings, payload: &J) {
    let iso = payload.get("iso").and_then(|v| v.as_str()).unwrap_or("").to_uppercase();
    // 실패는 상태 파일에 남긴다 (다시 누르면 다시 받는다)
    let _ = fetch_country(&settings.geo_dir, &iso).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify() {
        let sq: Vec<J> = (0..=100).map(|i| json!([i as f64 * 0.01, 0.0])).chain([json!([1.0, 1.0]), json!([0.0, 1.0]), json!([0.0, 0.0])]).collect();
        let fc = json!({"features": [{"properties": {"shapeID": "A", "shapeName": "x"}, "geometry": {"type": "Polygon", "coordinates": [sq]}}]});
        let out = simplify_collection(&fc, TOL, DECIMALS);
        let ring = &out["features"][0]["geometry"]["coordinates"][0];
        assert_eq!(ring.as_array().unwrap().len(), 5);
        assert_eq!(out["features"][0]["properties"]["id"], "A");
    }
}
