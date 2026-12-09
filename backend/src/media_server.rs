//! media: 원본 동영상·사진을 읽어 api 에 넘기는 작은 읽기 전용 서버 (예전 app/media_server.py, live_convert.py).
//! api 가 서명한 요청(종류·asset_id·만료 30초)만 받고, 경로를 받지 않으며, GET/HEAD 만 받는다.
//! 이제는 worker 프로세스 안에서 함께 돈다 (원본 읽기 권한이 있는 같은 컨테이너). `photos media` 로 따로 띄울 수도 있다.
use bytes::Bytes;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use deadpool_postgres::Pool;
use serde::Deserialize;

use crate::config::Settings;
use crate::db::{self, RowExt};
use crate::livemotion;
use crate::stream::{self, Target};
use crate::web::{ApiError, Why};

#[derive(Clone)]
pub struct MediaState {
    pub settings: Arc<Settings>,
    pub pool: Pool,
}

#[derive(Deserialize)]
pub struct StreamQuery {
    #[serde(default)]
    exp: Option<String>,
    #[serde(default)]
    sig: Option<String>,
    #[serde(default)]
    dl: Option<String>,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    part: Option<String>,
}

fn deny(why: &str, status: u16) -> Response {
    Response::builder().status(status).header("X-Media-Why", why).body(Body::empty()).unwrap()
}

pub fn router(st: MediaState) -> Router {
    Router::new()
        .route("/healthz", get(|| async { axum::Json(serde_json::json!({"ok": true})) }))
        .route("/stream/{kind}/{asset_id}", get(serve).head(serve))
        .with_state(st)
}

enum Opened {
    Target(Target),
    Live(tokio_postgres::Row),
}

async fn open_target(st: &MediaState, kind: &str, asset_id: &str) -> Result<Opened, ApiError> {
    let id = uuid::Uuid::parse_str(asset_id).map_err(|_| stream::not_found("no_row"))?;
    let row = {
        let conn = db::get(&st.pool).await?;
        conn.q1(stream::sql_for(kind), crate::args![id]).await?
    };
    let row = row.ok_or_else(|| stream::not_found("no_row"))?;
    let settings = st.settings.clone();
    let kind = kind.to_string();
    let asset_id = asset_id.to_string();
    if kind == "live" {
        return Ok(Opened::Live(row));
    }
    tokio::task::spawn_blocking(move || {
        let t = match kind.as_str() {
            "original" => stream::original_target(&settings, &asset_id, &row)?,
            "video" => stream::video_target(&settings, &asset_id, &row)?,
            _ => stream::motion_target(&settings, &asset_id, &row)?,
        };
        Ok(Opened::Target(t))
    })
    .await
    .map_err(|_| ApiError::new(500, "internal error"))?
}

async fn serve(
    State(st): State<MediaState>,
    method: Method,
    headers: HeaderMap,
    Path((kind, asset_id)): Path<(String, String)>,
    Query(q): Query<StreamQuery>,
) -> Response {
    if uuid::Uuid::parse_str(&asset_id).is_err() || crate::web::parse_uuid_lenient(&asset_id).is_none() {
        return deny("bad_id", 400);
    }
    let exp: i64 = match q.exp.as_deref().unwrap_or("0").parse() {
        Ok(v) => v,
        Err(_) => return crate::web::ApiError::unprocessable("exp: invalid integer").into_response(),
    };
    let sig = q.sig.clone().unwrap_or_default();
    if !stream::verify(&st.settings.session_secret, &kind, &asset_id, exp, &sig, crate::util::now_f64()) {
        tracing::warn!("media request rejected (signature/expiry) kind={kind}");
        return deny("bad_sig", 403);
    }
    let opened = match open_target(&st, &kind, &asset_id).await {
        Ok(t) => t,
        Err(e) => {
            return match &e.why {
                Some(why) => {
                    tracing::warn!("media open failed kind={kind} asset={asset_id} why={why}");
                    deny(why, 404)
                }
                None => {
                    tracing::warn!("media open error kind={kind} asset={asset_id} ({})", e.status);
                    deny("error", 500)
                }
            };
        }
    };
    let dl = q.dl.as_deref() == Some("1");
    let is_head = method == Method::HEAD;
    match opened {
        Opened::Live(row) => {
            let settings = st.settings.clone();
            let target = q.target.clone().unwrap_or_default();
            let part = q.part.clone().unwrap_or_else(|| "still".into());
            let aid = asset_id.clone();
            let res = tokio::task::spawn_blocking(move || convert(&settings, &aid, &row, &target, &part)).await;
            match res {
                Ok(Ok((body, mime, tag, fname))) => {
                    let etag = format!("\"{}\"", &crate::util::sha256_hex(tag.as_bytes())[..24]);
                    let mut mime = mime;
                    let mut b = Response::builder()
                        .status(200)
                        .header("ETag", etag)
                        .header("Cache-Control", "private, no-cache")
                        .header("Vary", "Cookie")
                        .header("X-Content-Type-Options", "nosniff")
                        .header("Content-Length", body.len().to_string());
                    if dl {
                        b = b.header("Content-Disposition", stream::content_disposition(&fname));
                        let l = fname.to_lowercase();
                        if l.ends_with(".heic") || l.ends_with(".heif") {
                            mime = "application/octet-stream".into();
                        }
                    }
                    b = b.header("Content-Type", mime);
                    if is_head {
                        b.body(Body::empty()).unwrap()
                    } else {
                        b.body(Body::from(body)).unwrap()
                    }
                }
                Ok(Err(e)) => match e.why {
                    Some(why) => deny(&why, 404),
                    None => {
                        tracing::warn!("live convert error asset={asset_id}");
                        deny("error", 500)
                    }
                },
                Err(_) => deny("error", 500),
            }
        }
        Opened::Target(t) => {
            let fname = if dl { t.filename.clone() } else { None };
            stream::respond(&headers, is_head, t.file, t.offset, t.length, &t.mime, &t.tag, fname.as_deref())
        }
    }
}

/// 404 이유를 실은 응답을 위로 돌려준다
pub fn why_of(resp: &Response) -> Option<String> {
    resp.extensions().get::<Why>().and_then(|w| w.0.to_str().ok()).map(|s| s.to_string())
}

// ---------------------------------------------------------------- live_convert

pub const TARGETS: [&str; 3] = ["galaxy", "iphone", "pc"];
/// 변환 결과를 메모리에 두는 총량 상한. 이보다 큰 한 건은 캐시에 넣지 않고 그때그때만 쓴다.
const CACHE_MAX_BYTES: usize = 128 * 1024 * 1024;

type CacheKey = (String, i64, i64, String, Option<i64>, Option<i64>);
struct Hit {
    still: Bytes,
    video: Option<Bytes>,
}
impl Hit {
    fn bytes(&self) -> usize {
        self.still.len() + self.video.as_ref().map_or(0, |v| v.len())
    }
}
/// 건수(2)와 총 바이트(cap) 둘 다 지킨다. 가장 오래 안 쓴 것부터 버리고, 방금 넣은 것은 남긴다.
fn trim_cache(c: &mut VecDeque<(CacheKey, Arc<Hit>)>, cap: usize) {
    let mut total: usize = c.iter().map(|(_, x)| x.bytes()).sum();
    while c.len() > 2 || (total > cap && c.len() > 1) {
        if let Some((_, old)) = c.pop_front() {
            total -= old.bytes();
        }
    }
}
static CONVERT_LOCK: Mutex<()> = Mutex::new(());
static CACHE: Mutex<VecDeque<(CacheKey, Arc<Hit>)>> = Mutex::new(VecDeque::new());

fn is_heif(rel: &str) -> bool {
    let e = crate::util::ext_lower(rel);
    e == ".heic" || e == ".heif"
}

/// MOTION_SQL 행에서 이 대상으로 바꿀 수 있는지 판단한다 (파일은 열지 않는다).
pub fn plan(r: &tokio_postgres::Row, target: &str) -> Result<Vec<&'static str>, ApiError> {
    let (fid, skey, rel, status, mstatus, msrc) = (r.oi64(0), r.s(1), r.s(2), r.os(6), r.os(7), r.os(8));
    let (vfid, vkey, vsize, vmtime, vstatus) = (r.oi64(12), r.os(13), r.oi64(15), r.oi64(16), r.os(18));
    if !TARGETS.contains(&target) {
        return Err(stream::not_found("live_target"));
    }
    if !status.as_deref().map(|s| stream::VISIBLE_STATUSES.contains(&s)).unwrap_or(false)
        || mstatus.as_deref() != Some("supported")
        || rel.is_empty()
        || !(is_heif(&rel) || matches!(crate::util::ext_lower(&rel).as_str(), ".jpg" | ".jpeg"))
    {
        return Err(stream::not_found("live_not_applicable"));
    }
    if (target == "galaxy" || target == "pc") && msrc.as_deref() == Some("sidecar_file") {
        if vfid != fid
            || vkey.as_deref() != Some(skey.as_str())
            || !vstatus.as_deref().map(|s| stream::VISIBLE_STATUSES.contains(&s)).unwrap_or(false)
            || vsize.unwrap_or(0) == 0
            || vmtime.is_none()
        {
            return Err(stream::not_found("live_pair"));
        }
        return Ok(if target == "galaxy" { vec!["still"] } else { vec!["still", "video"] });
    }
    if target == "iphone" && msrc.as_deref() == Some("embedded_range") {
        return Ok(vec!["still", "video"]);
    }
    Err(stream::not_found("live_native"))
}

pub(crate) fn read_checked(settings: &Settings, skey: &str, rel: &str, size: Option<i64>, mtime: Option<i64>, ino: Option<i64>) -> Result<Vec<u8>, ApiError> {
    let size = size.unwrap_or(0);
    if size == 0 || size > settings.live_max_mb.saturating_mul(1024 * 1024) {
        return Err(stream::not_found("live_too_big"));
    }
    let mut f = stream::open_checked(&stream::full_path(settings, skey, rel)?, size, mtime.unwrap_or(0), ino)?;
    let mut v = Vec::with_capacity(size as usize);
    use std::io::Read;
    f.read_to_end(&mut v).map_err(|_| stream::not_found("read"))?;
    Ok(v)
}

/// (바이트, mime, 태그, 파일 이름). 변환이 안 되면 404.
pub fn convert(settings: &Settings, asset_id: &str, r: &tokio_postgres::Row, target: &str, part: &str) -> Result<(Bytes, String, String, String), ApiError> {
    // 대표 사진 바꾸기(앱 0.21.34): "frame:<us>:<폭>" 은 그 장면의 그림, "key:<us>" 는 그 장면을 대표로 한 새 모션 포토 JPEG
    if target.starts_with("frame:") || target.starts_with("key:") {
        return crate::motionkey::convert(settings, asset_id, r, target);
    }
    let parts = plan(r, target)?;
    if !parts.contains(&part) {
        return Err(stream::not_found("live_part"));
    }
    let (skey, rel, size, mtime, ino) = (r.s(1), r.s(2), r.oi64(3), r.oi64(4), r.oi64(5));
    let (vkey, vrel, vsize, vmtime, vino) = (r.os(13), r.os(14), r.oi64(15), r.oi64(16), r.oi64(17));
    let key: CacheKey = (asset_id.to_string(), size.unwrap_or(0), mtime.unwrap_or(0), target.to_string(), vsize, vmtime);
    let find = || -> Option<Arc<Hit>> {
        let mut c = CACHE.lock().unwrap();
        let pos = c.iter().position(|(k, _)| *k == key)?;
        let item = c.remove(pos).unwrap();
        let h = item.1.clone();
        c.push_back(item);
        Some(h)
    };
    let hit = match find() {
        Some(h) => h,
        None => {
            let _g = CONVERT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            match find() {
                Some(h) => h,
                None => {
                    let photo = read_checked(settings, &skey, &rel, size, mtime, ino)?;
                    let vkey_s = vkey.clone().unwrap_or_default();
                    let vrel_s = vrel.clone().unwrap_or_default();
                    let conv = |e: livemotion::ConvertError| stream::not_found(format!("live_convert:{}", crate::util::trunc_chars(&e.0, 80)));
                    let h = if target == "pc" {
                        Hit {
                            still: Bytes::from(photo),
                            video: Some(Bytes::from(read_checked(settings, &vkey_s, &vrel_s, vsize, vmtime, vino)?)),
                        }
                    } else if target == "galaxy" {
                        let mov = read_checked(settings, &vkey_s, &vrel_s, vsize, vmtime, vino)?;
                        Hit { still: Bytes::from(livemotion::live_to_galaxy(&photo, &mov, None, None, None).map_err(conv)?), video: None }
                    } else {
                        let (heic, mov, _ident) = livemotion::motion_to_live(&photo).map_err(conv)?.ok_or_else(|| stream::not_found("live_convert:not motion"))?;
                        Hit { still: Bytes::from(heic), video: Some(Bytes::from(mov)) }
                    };
                    let h = Arc::new(h);
                    if h.bytes() <= CACHE_MAX_BYTES {
                        let mut c = CACHE.lock().unwrap();
                        c.push_back((key.clone(), h.clone()));
                        trim_cache(&mut c, CACHE_MAX_BYTES);
                    }
                    h
                }
            }
        }
    };
    let name = crate::util::basename(&rel).to_string();
    let (size, mtime) = (size.unwrap_or(0), mtime.unwrap_or(0));
    if part == "still" {
        return Ok((
            hit.still.clone(),
            "application/octet-stream".into(),
            format!("l|{asset_id}|{size}|{mtime}|{target}|still"),
            name,
        ));
    }
    let vname = match (&vrel, target) {
        (Some(v), "pc") if !v.is_empty() => crate::util::basename(v).to_string(),
        _ => {
            let stem = match name.rfind('.') {
                Some(i) if i > 0 => name[..i].to_string(),
                _ => name.clone(),
            };
            format!("{stem}.MOV")
        }
    };
    Ok((
        hit.video.clone().unwrap_or_default(),
        "video/quicktime".into(),
        format!("l|{asset_id}|{size}|{mtime}|{target}|video"),
        vname,
    ))
}

pub async fn run_standalone(settings: Arc<Settings>, addr: &str) -> anyhow::Result<()> {
    if settings.session_secret.len() < 32 {
        anyhow::bail!("APP_SESSION_SECRET (32자 이상) 이 필요하다");
    }
    let pool = db::make_pool(&settings.database_url, 4, std::time::Duration::from_secs(10))?;
    let app = router(MediaState { settings, pool });
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("media server listening on {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    fn hit(n: usize) -> Arc<Hit> {
        Arc::new(Hit { still: Bytes::from(vec![0u8; n]), video: Some(Bytes::from(vec![0u8; n])) })
    }
    fn key(i: i64) -> CacheKey {
        (format!("a{i}"), i, i, "pc".into(), None, None)
    }

    #[test]
    fn keeps_at_most_two_entries() {
        let mut c = VecDeque::new();
        for i in 0..4 {
            c.push_back((key(i), hit(10)));
            trim_cache(&mut c, 1000);
        }
        assert_eq!(c.len(), 2);
        assert_eq!(c.front().unwrap().0 .1, 2);
    }

    #[test]
    fn evicts_oldest_when_total_exceeds_cap_but_keeps_newest() {
        let mut c = VecDeque::new();
        c.push_back((key(1), hit(40)));
        c.push_back((key(2), hit(40))); // 합 160 > 100
        trim_cache(&mut c, 100);
        assert_eq!(c.len(), 1);
        assert_eq!(c.back().unwrap().0 .1, 2);
        // 하나만 남았으면 상한을 넘어도 더 버리지 않는다
        trim_cache(&mut c, 10);
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn bytes_counts_both_parts() {
        assert_eq!(hit(7).bytes(), 14);
    }
}
