//! 앞으로 먼저 보일 사진의 썸네일과 흐린 미리보기를 미리 만들어 둔다 (예전 worker/warm.py).
//! 폴더(최상위)마다 가장 최근 사진 N장과 전체에서 가장 최근 사진은 썸네일/흐린 미리보기가 있는지 주기적으로 확인하고 없으면 만든다.
use std::collections::{HashMap, HashSet};

use serde_json::{json, Value as J};

use super::clip;
use crate::config::Settings;
use crate::db::{Db, RowExt};
use crate::derivatives as dv;
use crate::jobs::{self, Enq};

const PER_FOLDER: i64 = 300;
const TOTAL: i64 = 6000;
const WARM_PRIORITY: i64 = 9;
const BACKFILL_CHUNK: i64 = 20000;
const CLIP_CHUNK: i64 = 300;

fn spec(size: i64) -> dv::Spec {
    *dv::IMAGE_SPECS.iter().find(|s| s.type_ == "thumb" && s.size == size).unwrap()
}

fn quiet(priority: i64, t: Option<chrono::DateTime<chrono::Utc>>) -> Enq {
    Enq { priority, requeue_running: false, notify: false, sort_time: t, ..Default::default() }
}

async fn ready_keys(conn: &Db, ks: &[String], chunk: usize) -> anyhow::Result<HashSet<String>> {
    let mut ready = HashSet::new();
    for c in ks.chunks(chunk) {
        for r in conn.q("SELECT cache_key FROM derivatives WHERE cache_key = ANY(%s) AND status = 'ready'", crate::args![c.to_vec()]).await? {
            ready.insert(r.s(0));
        }
    }
    Ok(ready)
}

pub async fn run(conn: &mut Db, settings: &Settings) -> anyhow::Result<J> {
    let rows = conn
        .qn(
            "SELECT id, source_key, relative_path, file_size, mtime_ns, file_ino, effective_time, placeholder IS NULL
             FROM (
                 SELECT a.*, row_number() OVER (PARTITION BY a.source_key, split_part(a.relative_path, '/', 1)
                                                ORDER BY a.effective_time DESC, a.id DESC) AS rn
                 FROM assets a WHERE a.status IN ('active', 'processing') AND a.media_type IN ('image', 'video')
             ) r
             WHERE rn <= %(per)s ORDER BY effective_time DESC, id DESC LIMIT %(total)s",
            vec![("per", PER_FOLDER.into()), ("total", TOTAL.into())],
        )
        .await?;
    let thumb = spec(480);
    let mut keys: Vec<(String, &tokio_postgres::Row)> = Vec::new();
    let mut seen = HashSet::new();
    for r in &rows {
        let (Some(size), Some(mt)) = (r.oi64(3), r.oi64(4)) else { continue };
        let k = dv::cache_key(&r.s(1), r.oi64(5), &r.s(2), size, mt, &thumb);
        if seen.insert(k.clone()) {
            keys.push((k, r));
        }
    }
    let ks: Vec<String> = keys.iter().map(|k| k.0.clone()).collect();
    let ready = ready_keys(conn, &ks, 1000).await?;
    let (mut derives, mut placeholders) = (0, 0);
    crate::tx!(conn, {
        for (key, r) in &keys {
            let aid = r.uuid(0).to_string();
            if !ready.contains(key) {
                jobs::enqueue(conn, "derive", &format!("derive:{aid}"), json!({"asset_id": aid}), quiet(WARM_PRIORITY, r.ots(6))).await?;
                derives += 1;
            } else if r.bool(7) {
                jobs::enqueue(conn, "placeholder", &format!("placeholder:{aid}"), json!({"asset_id": aid}), quiet(WARM_PRIORITY, r.ots(6))).await?;
                placeholders += 1;
            }
        }
        conn.exec("SELECT pg_notify(%s, '')", crate::args![jobs::JOB_CHANNEL]).await?;
        Ok(())
    })?;
    placeholders += backfill_placeholders(conn).await?;
    if settings.grid_clips {
        backfill_clips(conn, settings).await?;
    }
    if derives > 0 || placeholders > 0 {
        tracing::info!("warm: checked {} recent photos, queued {derives} thumbnails, {placeholders} previews", keys.len());
    }
    Ok(json!({"checked": keys.len(), "derive": derives, "placeholder": placeholders}))
}

/// 흐린 미리보기가 없는 사진 중 160px 썸네일 파일이 이미 있는 것을 최근 순으로 등록한다
async fn backfill_placeholders(conn: &mut Db) -> anyhow::Result<usize> {
    let rows = conn
        .q(
            "SELECT id, source_key, relative_path, file_size, mtime_ns, file_ino, effective_time FROM assets \
             WHERE placeholder IS NULL AND status IN ('active', 'processing') AND file_size IS NOT NULL AND mtime_ns IS NOT NULL \
             ORDER BY effective_time DESC LIMIT %s",
            crate::args![BACKFILL_CHUNK],
        )
        .await?;
    let t160 = spec(160);
    let mut keys: HashMap<String, &tokio_postgres::Row> = HashMap::new();
    for r in &rows {
        keys.insert(dv::cache_key(&r.s(1), r.oi64(5), &r.s(2), r.i64(3), r.i64(4), &t160), r);
    }
    let ks: Vec<String> = keys.keys().cloned().collect();
    let ready = ready_keys(conn, &ks, 2000).await?;
    let mut n = 0;
    crate::tx!(conn, {
        for key in &ready {
            let r = keys[key];
            let aid = r.uuid(0).to_string();
            jobs::enqueue(conn, "placeholder", &format!("placeholder:{aid}"), json!({"asset_id": aid}), quiet(-11, r.ots(6))).await?;
            n += 1;
        }
        Ok(())
    })?;
    Ok(n)
}

/// 최근 영상·라이브 포토 중 작은 영상이 아직 없는 것을 최근 순으로 등록한다
async fn backfill_clips(conn: &mut Db, settings: &Settings) -> anyhow::Result<i64> {
    let rows = conn
        .q(
            "SELECT id, source_key, relative_path, file_size, mtime_ns, file_ino, effective_time FROM assets \
             WHERE status = 'active' AND file_size IS NOT NULL AND mtime_ns IS NOT NULL \
             AND (media_type = 'video' OR (media_type = 'image' AND motion_status = 'supported')) \
             ORDER BY effective_time DESC LIMIT %s",
            crate::args![CLIP_CHUNK * 3],
        )
        .await?;
    let mut n = 0;
    crate::tx!(conn, {
        for r in &rows {
            let Some(p) = clip::path_for(&settings.derivative_root, &clip::key_for(&r.s(1), r.oi64(5), &r.s(2), r.i64(3), r.i64(4))) else { continue };
            if std::path::Path::new(&p).is_file() || std::path::Path::new(&format!("{p}.fail")).is_file() {
                continue;
            }
            let aid = r.uuid(0).to_string();
            jobs::enqueue(conn, "clip", &format!("clip:{aid}"), json!({"asset_id": aid}), quiet(-9, r.ots(6))).await?;
            n += 1;
            if n >= CLIP_CHUNK {
                break;
            }
        }
        Ok(())
    })?;
    if n > 0 {
        tracing::info!("warm: queued {n} grid clips");
    }
    Ok(n)
}
