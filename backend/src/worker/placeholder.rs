//! 그리드용 흐린 미리보기(placeholder): 32px '불투명 유리' JPEG 을 assets.placeholder 에 저장한다.
//!
//! 만드는 순서 (가장 싼 방법부터):
//!   1. 이미 만들어진 160px 썸네일 파일에서
//!   2. 원본에서 빠르게: JPEG 은 1/8 축소 디코딩, HEIC 는 파일 안의 작은 썸네일
//!   3. 그 밖의 형식과 동영상은 derive 가 원본을 디코딩할 때 같이 만든다.
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::api::timeline::TRow;
use crate::config::Settings;
use crate::db::{Db, DbError, RowExt};
use crate::derivatives as dv;
use crate::imaging::{self, Rgb};
use crate::jobs::{self, Enq};

pub const JOB_PRIORITY: i64 = -11;

fn thumb_spec() -> dv::Spec {
    dv::IMAGE_SPECS.iter().find(|s| s.type_ == "thumb" && s.size == 160).copied().unwrap()
}

pub fn make(img: &Rgb) -> Vec<u8> {
    imaging::placeholder(img)
}

pub async fn store(conn: &Db, asset_id: uuid::Uuid, data: &[u8], size: i64, mtime_ns: i64) -> Result<(), DbError> {
    conn.exec(
        "UPDATE assets SET placeholder = %s WHERE id = %s AND file_size = %s AND mtime_ns = %s",
        crate::args![data.to_vec(), asset_id, size, mtime_ns],
    )
    .await?;
    Ok(())
}

pub async fn enqueue(conn: &Db, asset_id: &str) -> Result<(), DbError> {
    jobs::enqueue(conn, "placeholder", &format!("placeholder:{asset_id}"), json!({"asset_id": asset_id}), Enq { priority: JOB_PRIORITY, ..Default::default() }).await?;
    Ok(())
}

async fn thumb_path(conn: &Db, settings: &Settings, source_key: &str, rel: &str, size: i64, mtime_ns: i64, ino: Option<i64>) -> Result<Option<String>, DbError> {
    let key = dv::cache_key(source_key, ino, rel, size, mtime_ns, &thumb_spec());
    let row = conn.q1("SELECT storage_path FROM derivatives WHERE cache_key = %s AND status = 'ready'", crate::args![key]).await?;
    Ok(row.and_then(|r| dv::resolve_cache_path(&settings.derivative_root, &r.s(0))))
}

fn load(path: &str) -> Option<Rgb> {
    imaging::decode_file(path).ok().map(|(img, _)| img)
}

/// from_source=false: 이미 만들어진 160px 썸네일 파일에서만 만든다 (원본을 읽지 않는다).
/// from_source=true: 화면에 보이는 사진용. 썸네일이 없으면 원본을 빠르게 읽어서 만든다.
pub async fn make_for_asset(conn: &Db, settings: &Settings, asset_id: &str, from_source: bool) -> anyhow::Result<&'static str> {
    let Ok(aid) = uuid::Uuid::parse_str(asset_id) else { return Ok("skipped") };
    let row = conn
        .q1(
            "SELECT source_key, relative_path, media_type, file_size, mtime_ns, file_ino, status, placeholder IS NOT NULL FROM assets WHERE id = %s",
            crate::args![aid],
        )
        .await?;
    let Some(row) = row else { return Ok("skipped") };
    let status = row.s(6);
    if !(status == "processing" || status == "active") || row.bool(7) || row.oi64(3).is_none() || row.oi64(4).is_none() {
        return Ok("skipped");
    }
    let (source_key, rel, kind) = (row.s(0), row.s(1), row.s(2));
    let (size, mtime_ns, ino) = (row.i64(3), row.i64(4), row.oi64(5));
    let mut img: Option<Rgb> = None;
    if let Some(p) = thumb_path(conn, settings, &source_key, &rel, size, mtime_ns, ino).await? {
        img = tokio::task::spawn_blocking(move || load(&p)).await?;
    }
    if img.is_none() && kind == "image" && from_source {
        let Some(source) = settings.source(&source_key) else { return Ok("skipped") };
        let full = super::full_path(source, &rel)?;
        let Ok(st) = std::fs::symlink_metadata(&full) else { return Ok("skipped") };
        if (st.size() as i64, st.mtime() * 1_000_000_000 + st.mtime_nsec()) != (size, mtime_ns) {
            return Ok("stale");
        }
        let p = full.to_string_lossy().into_owned();
        img = tokio::task::spawn_blocking(move || imaging::fast_source(&p)).await?;
    }
    let Some(img) = img else { return Ok("deferred") };
    let data = tokio::task::spawn_blocking(move || make(&img)).await?;
    store(conn, aid, &data, size, mtime_ns).await?;
    Ok("made")
}

/// 타임라인 응답 직전에, 흐린 미리보기가 없는데 작은 썸네일 파일은 있는 사진의 것을 바로 만든다.
/// 돌려주는 값: {asset_id: 만든 JPEG bytes}. 시간 예산을 넘으면 멈춘다.
pub async fn fill_from_thumbs(conn: &Db, settings: &Settings, rows: &[TRow], budget_seconds: f64) -> anyhow::Result<HashMap<String, Vec<u8>>> {
    let mut made = HashMap::new();
    let deadline = Instant::now() + Duration::from_secs_f64(budget_seconds);
    for r in rows {
        if Instant::now() > deadline {
            break;
        }
        let (Some(size), Some(mtime)) = (r.size, r.mtime) else { continue };
        if r.placeholder.is_some() {
            continue;
        }
        let Some(p) = thumb_path(conn, settings, &r.source_key, &r.rel, size, mtime, r.ino).await? else { continue };
        let data = tokio::task::spawn_blocking(move || load(&p).map(|img| make(&img))).await?;
        let Some(data) = data else { continue };
        store(conn, r.id, &data, size, mtime).await?;
        made.insert(r.id.to_string(), data);
    }
    Ok(made)
}
