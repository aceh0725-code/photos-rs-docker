//! sync_path / sync_dir 작업 처리 (예전 worker/sync.py).
//!
//! - sync_path: 파일 하나를 stat 해서 있으면 색인, 없으면 missing 처리한다. 순서와 중복에 안전하다(멱등).
//! - sync_dir : 디렉터리 하위를 DB 와 대조해 새로 생기거나 바뀐 파일은 sync_path 로 넘기고, 사라진 파일은 missing 처리한다.
//! 원본은 읽기만 한다. 심볼릭 링크는 따라가지 않으며 소스 루트 밖으로 나가는 경로는 거부한다.
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde_json::json;
use uuid::Uuid;

use super::{full_path, metadata, motion, mtime_ns, JobErr};
use crate::config::{Settings, Source};
use crate::db::{self, Db, RowExt};
use crate::filters::{is_ignored, media_kind};
use crate::jobs::{self, Enq};
use crate::records_state;

pub const SCAN_JOB_PRIORITY: i64 = -10;
pub const DERIVE_JOB_PRIORITY: i64 = -15;
const FUTURE_MTIME_SLACK: f64 = 3600.0;
const UP_TO_DATE: [&str; 3] = ["active", "processing", "error"];
const FRESH_DERIVE_PRIORITY: i64 = 5;

fn id64(n: u64) -> Option<i64> {
    (n < (1u64 << 63)).then_some(n as i64)
}

pub async fn ensure_folder(conn: &Db, key: &str, rel: &str) -> anyhow::Result<i64> {
    let mut chain = vec![String::new()];
    if !rel.is_empty() {
        let parts: Vec<&str> = rel.split('/').collect();
        for i in 0..parts.len() {
            chain.push(parts[..=i].join("/"));
        }
    }
    let mut parent: Option<i64> = None;
    for path in chain {
        let row = conn.q1("SELECT id, missing_at FROM folders WHERE source_key = %s AND relative_path = %s", crate::args![key, path.clone()]).await?;
        let id = match row {
            Some(r) => {
                if r.ots(1).is_some() {
                    conn.exec("UPDATE folders SET missing_at = NULL WHERE id = %s", crate::args![r.i64(0)]).await?;
                }
                r.i64(0)
            }
            None => conn
                .q1(
                    "INSERT INTO folders (source_key, relative_path, parent_id) VALUES (%s, %s, %s) \
                     ON CONFLICT (source_key, relative_path) DO UPDATE SET parent_id = EXCLUDED.parent_id RETURNING id",
                    crate::args![key, path, parent],
                )
                .await?
                .map(|r| r.i64(0))
                .unwrap_or(0),
        };
        parent = Some(id);
    }
    Ok(parent.unwrap_or(0))
}

pub async fn set_status(conn: &Db, key: &str, rel: &str, status: &str, tz: &str) -> anyhow::Result<()> {
    if status == "missing" || status == "inaccessible" {
        let ids: Vec<Uuid> = conn
            .q("SELECT id FROM assets WHERE source_key = %s AND relative_path = %s AND status IN ('active', 'processing')", crate::args![key, rel])
            .await?
            .iter()
            .map(|r| r.uuid(0))
            .collect();
        if !ids.is_empty() {
            records_state::note_removed(conn, &ids, tz).await;
        }
    }
    conn.exec(
        "UPDATE assets SET status = %s, updated_at = now() WHERE source_key = %s AND relative_path = %s AND status <> %s",
        crate::args![status, key, rel, status],
    )
    .await?;
    Ok(())
}

/// 최근 사진일수록 높은 우선순위 (-15 ~ -12). 이틀 안의 새 사진은 색인(-10)보다도 앞선다.
pub fn derive_priority(t: Option<DateTime<Utc>>) -> i64 {
    let Some(t) = t else { return DERIVE_JOB_PRIORITY };
    let age_days = (Utc::now() - t).num_seconds().div_euclid(86400);
    if age_days <= 2 {
        FRESH_DERIVE_PRIORITY
    } else if age_days <= 31 {
        DERIVE_JOB_PRIORITY + 3
    } else if age_days <= 366 {
        DERIVE_JOB_PRIORITY + 2
    } else if age_days <= 3 * 366 {
        DERIVE_JOB_PRIORITY + 1
    } else {
        DERIVE_JOB_PRIORITY
    }
}

pub async fn enqueue_derive(conn: &Db, asset_id: Uuid, t: Option<DateTime<Utc>>) -> anyhow::Result<()> {
    jobs::enqueue(conn, "derive", &format!("derive:{asset_id}"), json!({"asset_id": asset_id.to_string()}), Enq { priority: derive_priority(t), sort_time: t, ..Default::default() })
        .await?;
    Ok(())
}

/// 파이썬 datetime.fromtimestamp(ns / 1e9) 와 같은 값
pub fn mtime_instant(ns: i64) -> DateTime<Utc> {
    crate::util::ts_from_epoch(ns as f64 / 1e9)
}

/// 날짜가 말이 되는가 (1990년 이후, 내일까지). 파일 수정 시각이 2185년처럼 틀어진 경우를 걸러 낸다.
pub fn sane_time(t: DateTime<Utc>) -> bool {
    use chrono::Datelike;
    t.year() >= 1990 && t < Utc::now() + chrono::Duration::days(2)
}

/// 촬영 날짜가 없는 파일의 대체 날짜: 수정 시각이 틀어졌으면 변경 시각(ctime), 그것도 틀어졌으면 지금.
pub fn fallback_time(st: &std::fs::Metadata) -> DateTime<Utc> {
    use std::os::unix::fs::MetadataExt;
    let m = mtime_instant(mtime_ns(st));
    if sane_time(m) {
        return m;
    }
    let c = crate::util::ts_from_epoch(st.ctime() as f64 + st.ctime_nsec() as f64 / 1e9);
    if sane_time(c) {
        c
    } else {
        Utc::now()
    }
}

/// 같은 (dev, ino, 크기, mtime)이고 옛 경로가 더 이상 존재하지 않는 자산의 id
async fn find_moved(conn: &Db, source: &Source, rel: &str, st: &std::fs::Metadata) -> anyhow::Result<Option<Uuid>> {
    let (Some(dev), Some(ino)) = (id64(st.dev()), id64(st.ino())) else { return Ok(None) };
    let rows = conn
        .q(
            "SELECT id, relative_path FROM assets WHERE source_key = %s AND file_dev = %s AND file_ino = %s \
             AND file_size = %s AND mtime_ns = %s AND relative_path <> %s",
            crate::args![source.key.clone(), dev, ino, st.len() as i64, mtime_ns(st), rel],
        )
        .await?;
    for r in &rows {
        let Ok(old) = full_path(source, &r.s(1)) else { continue };
        if std::fs::symlink_metadata(&old).is_err() {
            return Ok(Some(r.uuid(0)));
        }
    }
    Ok(None)
}

/// 사용자가 반영한 보정값(meta_overrides applied)은 파일을 다시 읽어도 지우지 않는다. 새로 읽은 값은 orig_* 에 둔다.
async fn keep_overrides(conn: &Db, key: &str, rel: &str, meta: &mut metadata::Meta, fallback: DateTime<Utc>) -> anyhow::Result<()> {
    let Some(r) = conn
        .q1(
            "SELECT o.asset_id, o.lat, o.lon, o.capture_time, o.capture_tz_min FROM meta_overrides o JOIN assets a ON a.id = o.asset_id \
             WHERE a.source_key = %s AND a.relative_path = %s AND o.status = 'applied'",
            crate::args![key, rel],
        )
        .await?
    else {
        return Ok(());
    };
    let (aid, lat, lon, ct, tzm) = (r.uuid(0), r.of64(1), r.of64(2), r.ots(3), r.oi64(4));
    conn.exec(
        "UPDATE meta_overrides SET orig_lat = %s, orig_lon = %s, orig_alt_m = %s, orig_alt_ref = %s, orig_capture_time = %s, orig_effective_time = %s, \
         orig_tz = %s, orig_tz_min = %s WHERE asset_id = %s",
        crate::args![
            meta.gps_latitude,
            meta.gps_longitude,
            meta.gps_altitude_m,
            meta.gps_altitude_ref,
            meta.capture_time,
            Some(meta.capture_time.unwrap_or(fallback)),
            meta.capture_tz.clone(),
            meta.capture_tz_min,
            aid
        ],
    )
    .await?;
    if lat.is_some() {
        meta.gps_latitude = lat;
        meta.gps_longitude = lon;
        meta.gps_altitude_m = None;
        meta.gps_altitude_ref = None;
    }
    if ct.is_some() {
        meta.capture_time = ct;
    }
    if tzm.is_some() || ct.is_some() {
        meta.capture_tz = Some("offset".into());
        if tzm.is_some() {
            meta.capture_tz_min = tzm;
        }
    }
    Ok(())
}

fn rpartition(rel: &str) -> (&str, &str) {
    match rel.rfind('/') {
        Some(i) => (&rel[..i], &rel[i + 1..]),
        None => ("", rel),
    }
}

fn now_secs() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// 결과를 짧은 문자열로 돌려준다 (로그용). 경로는 담지 않는다.
pub async fn sync_path(conn: &mut Db, settings: &Settings, source: &Source, rel: &str) -> anyhow::Result<&'static str> {
    let tzname = settings.app_timezone.as_str();
    let full = full_path(source, rel)?;
    let kind = media_kind(rel);
    if rel.is_empty() || kind.is_none() || is_ignored(rel) || !source.allows_file(rel) {
        return Ok("skipped");
    }
    let kind = kind.unwrap();
    let st = match std::fs::symlink_metadata(&full) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            set_status(conn, &source.key, rel, "inaccessible", tzname).await?;
            return Ok("inaccessible");
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ENOTDIR) => {
            set_status(conn, &source.key, rel, "missing", tzname).await?;
            return Ok("missing");
        }
        Err(e) => return Err(e.into()),
    };
    if !st.file_type().is_file() {
        set_status(conn, &source.key, rel, "missing", tzname).await?;
        return Ok("missing");
    }
    let mtime = mtime_ns(&st);
    let size = st.len() as i64;
    let age = now_secs() - mtime as f64 / 1e9;
    if -FUTURE_MTIME_SLACK < age && age < settings.stable_seconds {
        return Err(JobErr::Defer(settings.stable_seconds - age + 0.5).into());
    }
    let existing = conn
        .q1("SELECT id, file_size, mtime_ns, status, effective_time FROM assets WHERE source_key = %s AND relative_path = %s", crate::args![source.key.clone(), rel])
        .await?;
    if let Some(e) = &existing {
        let bad_time = e.ots(4).map_or(false, |t| {
            use chrono::Datelike;
            t.year() < 1990 || t.year() > Utc::now().year() + 1
        }); // 예전에 틀어진 날짜로 저장된 것은 다시 계산
        if !bad_time && e.oi64(1) == Some(size) && e.oi64(2) == Some(mtime) && UP_TO_DATE.contains(&e.s(3).as_str()) {
            conn.exec("UPDATE assets SET last_verified_at = now() WHERE id = %s", crate::args![e.uuid(0)]).await?;
            if e.s(3) == "processing" {
                enqueue_derive(conn, e.uuid(0), e.ots(4)).await?;
            }
            return Ok("unchanged");
        }
    }
    let (parent_rel, name) = rpartition(rel);
    if existing.is_none() {
        if let Some(moved) = find_moved(conn, source, rel, &st).await? {
            let folder_id = ensure_folder(conn, &source.key, parent_rel).await?;
            let r = crate::tx!(conn, {
                Ok(conn
                    .q1(
                        "UPDATE assets SET relative_path = %s, filename = %s, folder_id = %s, \
                         status = CASE WHEN status IN ('active', 'processing') THEN status ELSE 'processing' END, \
                         updated_at = now(), last_verified_at = now() WHERE id = %s RETURNING status, effective_time",
                        crate::args![rel, name, folder_id, moved],
                    )
                    .await?)
            });
            match r {
                Ok(row) => {
                    if let Some(row) = row {
                        if row.s(0) == "processing" {
                            enqueue_derive(conn, moved, row.ots(1)).await?;
                        }
                    }
                    return Ok("moved");
                }
                Err(e) if db::is_unique_violation(&e) => {} // 동시에 같은 경로가 생겼다. 새 파일로 처리한다.
                Err(e) => return Err(e),
            }
        }
    }

    let tz = settings.tz();
    let timeout = settings.ffprobe_timeout_seconds;
    let full2: PathBuf = full.clone();
    let res = tokio::task::spawn_blocking(move || metadata::extract(&full2, kind, &tz, timeout)).await?;
    let (meta, status) = match res {
        Ok(m) => (Some(m), "processing"),
        Err(JobErr::Media(e)) => {
            tracing::warn!("unreadable media ({e})");
            (None, "error")
        }
        Err(JobErr::Tool(e)) => return Err(JobErr::Transient(e).into()),
        Err(JobErr::Missing) => {
            set_status(conn, &source.key, rel, "missing", tzname).await?;
            return Err(JobErr::Defer(settings.stable_seconds).into());
        }
        Err(e) => return Err(e.into()),
    };
    let after = std::fs::symlink_metadata(&full)?;
    if (after.len() as i64, mtime_ns(&after)) != (size, mtime) {
        return Err(JobErr::Defer(settings.stable_seconds).into());
    }
    let mut meta = meta.unwrap_or_default();
    let fallback = fallback_time(&after);
    keep_overrides(conn, &source.key, rel, &mut meta, fallback).await?;
    let folder_id = ensure_folder(conn, &source.key, parent_rel).await?;
    let m = meta.clone();
    let asset_id: Uuid = crate::tx!(conn, {
        let row = conn
            .qn1(
                "INSERT INTO assets (source_type, source_key, folder_id, relative_path, filename, media_type, mime_type,
                    file_size, mtime_ns, capture_time, effective_time, width, height, orientation,
                    file_dev, file_ino, status, last_verified_at)
                VALUES (%(source_type)s, %(key)s, %(folder)s, %(rel)s, %(name)s, %(kind)s, %(mime)s,
                    %(size)s, %(mtime)s, %(capture)s, %(effective)s, %(w)s, %(h)s, %(orient)s,
                    %(dev)s, %(ino)s, %(status)s, now())
                ON CONFLICT (source_key, relative_path) DO UPDATE SET
                    folder_id = EXCLUDED.folder_id, filename = EXCLUDED.filename, media_type = EXCLUDED.media_type,
                    mime_type = EXCLUDED.mime_type, file_size = EXCLUDED.file_size, mtime_ns = EXCLUDED.mtime_ns,
                    capture_time = EXCLUDED.capture_time, effective_time = EXCLUDED.effective_time,
                    width = EXCLUDED.width, height = EXCLUDED.height, orientation = EXCLUDED.orientation,
                    file_dev = EXCLUDED.file_dev, file_ino = EXCLUDED.file_ino, status = EXCLUDED.status,
                    placeholder = CASE WHEN assets.file_size IS DISTINCT FROM EXCLUDED.file_size
                                         OR assets.mtime_ns IS DISTINCT FROM EXCLUDED.mtime_ns
                                       THEN NULL ELSE assets.placeholder END,
                    updated_at = now(), last_verified_at = now()
                RETURNING id",
                vec![
                    ("source_type", source.type_.clone().into()),
                    ("key", source.key.clone().into()),
                    ("folder", folder_id.into()),
                    ("rel", rel.into()),
                    ("name", name.into()),
                    ("kind", kind.into()),
                    ("mime", m.mime_type.clone().into()),
                    ("size", size.into()),
                    ("mtime", mtime.into()),
                    ("capture", m.capture_time.into()),
                    ("effective", Some(m.capture_time.unwrap_or(fallback)).into()),
                    ("w", m.width.into()),
                    ("h", m.height.into()),
                    ("orient", m.orientation.into()),
                    ("dev", id64(st.dev()).into()),
                    ("ino", id64(st.ino()).into()),
                    ("status", status.into()),
                ],
            )
            .await?;
        let id = row.map(|r| r.uuid(0)).ok_or_else(|| anyhow::anyhow!("insert returned nothing"))?;
        if status == "processing" {
            conn.qn(
                "INSERT INTO asset_metadata (asset_id, camera_make, camera_model, lens_model, iso, aperture,
                    shutter_speed, focal_length, gps_latitude, gps_longitude, duration_seconds,
                    gps_altitude_m, gps_altitude_ref, capture_tz, capture_tz_min, env_exif_v)
                VALUES (%(id)s, %(make)s, %(model)s, %(lens)s, %(iso)s, %(ap)s, %(ss)s, %(fl)s, %(lat)s, %(lon)s, %(dur)s,
                    %(alt)s, %(altref)s, %(tz)s, %(tzmin)s, 1)
                ON CONFLICT (asset_id) DO UPDATE SET
                    camera_make = EXCLUDED.camera_make, camera_model = EXCLUDED.camera_model,
                    lens_model = EXCLUDED.lens_model, iso = EXCLUDED.iso, aperture = EXCLUDED.aperture,
                    shutter_speed = EXCLUDED.shutter_speed, focal_length = EXCLUDED.focal_length,
                    gps_latitude = EXCLUDED.gps_latitude, gps_longitude = EXCLUDED.gps_longitude,
                    duration_seconds = EXCLUDED.duration_seconds,
                    gps_altitude_m = EXCLUDED.gps_altitude_m, gps_altitude_ref = EXCLUDED.gps_altitude_ref,
                    capture_tz = EXCLUDED.capture_tz, capture_tz_min = EXCLUDED.capture_tz_min, env_exif_v = 1",
                vec![
                    ("id", id.into()),
                    ("make", m.camera_make.clone().into()),
                    ("model", m.camera_model.clone().into()),
                    ("lens", m.lens_model.clone().into()),
                    ("iso", m.iso.into()),
                    ("ap", m.aperture.into()),
                    ("ss", m.shutter_speed.into()),
                    ("fl", m.focal_length.into()),
                    ("lat", m.gps_latitude.into()),
                    ("lon", m.gps_longitude.into()),
                    ("dur", m.duration_seconds.into()),
                    ("alt", m.gps_altitude_m.into()),
                    ("altref", m.gps_altitude_ref.into()),
                    ("tz", m.capture_tz.clone().into()),
                    ("tzmin", m.capture_tz_min.into()),
                ],
            )
            .await?;
        } else {
            conn.exec("DELETE FROM asset_metadata WHERE asset_id = %s", crate::args![id]).await?;
        }
        Ok(id)
    })?;
    if status == "processing" {
        // 라이브 포토 / 모션 포토 분석: 결과는 DB 에만 둔다. 분석이 실패해도 색인은 계속된다.
        let mo = if motion::wants(rel, kind) {
            let f = full.clone();
            let k = kind.to_string();
            tokio::task::spawn_blocking(move || motion::analyze(&f, &k, size)).await?
        } else {
            motion::Motion::default()
        };
        crate::tx!(conn, { motion::store(conn, asset_id, &mo).await })?;
        // 사진과 짝 MOV 가 동시에 색인되면 두 트랜잭션이 서로의 아직 확정 안 된 행을 못 봐 둘 다 짝을 못 짓는다. 확정한 뒤 한 번 더 맞춘다
        motion::link(conn, asset_id).await?;
        enqueue_derive(conn, asset_id, Some(meta.capture_time.unwrap_or(fallback))).await?;
        return Ok("indexed");
    }
    Ok("error")
}

fn under(path: &str, base: &str) -> bool {
    base.is_empty() || path.starts_with(&format!("{base}/"))
}

pub struct DirResult {
    pub queued: usize,
    pub seen: usize,
    pub missing: usize,
    pub inaccessible: usize,
}

impl std::fmt::Display for DirResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{{'queued': {}, 'seen': {}, 'missing': {}, 'inaccessible': {}}}", self.queued, self.seen, self.missing, self.inaccessible)
    }
}

/// 디렉터리를 DB 와 대조한다. recursive=false 이면 이 디렉터리의 직접 항목만 본다 (주기 보정용).
pub async fn sync_dir(conn: &mut Db, settings: &Settings, source: &Source, rel: &str, mut recursive: bool, heartbeat: Option<&(dyn Fn() -> futures::future::BoxFuture<'static, ()> + Sync)>) -> anyhow::Result<DirResult> {
    let tzname = settings.app_timezone.as_str();
    let top = full_path(source, rel)?;
    let st = match std::fs::symlink_metadata(&top) {
        Ok(m) => Some(m),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Err(JobErr::Transient("directory not accessible".into()).into()),
        Err(_) => None,
    };
    let gone_dir = st.map(|m| !m.file_type().is_dir()).unwrap_or(true);
    if gone_dir && rel.is_empty() {
        return Err(JobErr::Transient("source root unavailable".into()).into());
    }
    if gone_dir {
        recursive = true;
        conn.exec(
            "UPDATE folders SET missing_at = now() WHERE source_key = %s AND missing_at IS NULL AND (relative_path = %s OR starts_with(relative_path, %s))",
            crate::args![source.key.clone(), rel, format!("{rel}/")],
        )
        .await?;
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut unreadable: Vec<String> = Vec::new();
    let (mut queued, mut bad_names) = (0usize, 0usize);
    let mut top_folder_id = None;
    let mut stack: Vec<(String, PathBuf)> = if gone_dir { vec![] } else { vec![(rel.to_string(), top.clone())] };
    while let Some((cur_rel, cur_full)) = stack.pop() {
        if let Some(hb) = heartbeat {
            hb().await;
        }
        let dir_mtime = match std::fs::metadata(&cur_full) {
            Ok(m) => mtime_ns(&m),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                unreadable.push(cur_rel);
                continue;
            }
            Err(_) => continue,
        };
        let entries: Vec<std::fs::DirEntry> = match std::fs::read_dir(&cur_full) {
            Ok(it) => it.filter_map(|e| e.ok()).collect(),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                unreadable.push(cur_rel);
                continue;
            }
            Err(_) => continue,
        };
        let folder_id = ensure_folder(conn, &source.key, &cur_rel).await?;
        if cur_rel == rel {
            top_folder_id = Some(folder_id);
        }
        let known: HashMap<String, tokio_postgres::Row> = conn
            .q("SELECT relative_path, id, file_size, mtime_ns, status, effective_time FROM assets WHERE folder_id = %s", crate::args![folder_id])
            .await?
            .into_iter()
            .map(|r| (r.s(0), r))
            .collect();
        let known_dirs: HashSet<String> = if recursive {
            HashSet::new()
        } else {
            conn.q("SELECT relative_path FROM folders WHERE parent_id = %s AND missing_at IS NULL", crate::args![folder_id]).await?.iter().map(|r| r.s(0)).collect()
        };
        for e in entries {
            let fname = e.file_name();
            let Some(name) = fname.to_str() else {
                // UTF-8 이 아닌 이름은 DB 에 넣을 수 없다 (예전 has_valid_name)
                let child_probe = fname.to_string_lossy();
                if !is_ignored(&if cur_rel.is_empty() { child_probe.to_string() } else { format!("{cur_rel}/{child_probe}") }) {
                    bad_names += 1;
                }
                continue;
            };
            let child = if cur_rel.is_empty() { name.to_string() } else { format!("{cur_rel}/{name}") };
            if is_ignored(&child) {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if !source.allows_dir(&child) {
                    continue;
                }
                if recursive {
                    stack.push((child, e.path()));
                } else if !known_dirs.contains(&child) {
                    jobs::enqueue(
                        conn,
                        "sync_dir",
                        &format!("sync_dir:{}:{child}", source.key),
                        json!({"source_key": source.key, "relative_path": child}),
                        Enq { priority: SCAN_JOB_PRIORITY, ..Default::default() },
                    )
                    .await?;
                    queued += 1;
                }
                continue;
            }
            if media_kind(&child).is_none() || !source.allows_file(&child) || !ft.is_file() {
                continue;
            }
            seen.insert(child.clone());
            let Ok(est) = std::fs::symlink_metadata(e.path()) else { continue };
            let k = known.get(&child);
            let changed = match k {
                None => true,
                Some(k) => k.oi64(2) != Some(est.len() as i64) || k.oi64(3) != Some(mtime_ns(&est)) || !UP_TO_DATE.contains(&k.s(4).as_str()) || k.ots(5).map_or(false, |t| {
                    use chrono::Datelike;
                    t.year() < 1990 || t.year() > Utc::now().year() + 1 // 틀어진 날짜로 저장된 것은 다시 계산
                }),
            };
            if changed {
                jobs::enqueue(
                    conn,
                    "sync_path",
                    &format!("sync_path:{}:{child}", source.key),
                    json!({"source_key": source.key, "relative_path": child}),
                    Enq { priority: SCAN_JOB_PRIORITY, ..Default::default() },
                )
                .await?;
                queued += 1;
            } else if let Some(k) = k {
                if k.s(4) == "processing" {
                    enqueue_derive(conn, k.uuid(1), k.ots(5)).await?;
                }
            }
        }
        conn.exec("UPDATE folders SET mtime_ns = %s, dirty = false WHERE id = %s", crate::args![dir_mtime, folder_id]).await?;
    }

    let subtree_sql = "SELECT id, relative_path FROM assets WHERE source_key = %s AND status <> 'missing' AND (%s = '' OR starts_with(relative_path, %s))";
    let mut rows = if recursive {
        conn.q(subtree_sql, crate::args![source.key.clone(), rel, format!("{rel}/")]).await?
    } else if let Some(fid) = top_folder_id {
        conn.q("SELECT id, relative_path FROM assets WHERE folder_id = %s AND status <> 'missing'", crate::args![fid]).await?
    } else {
        vec![]
    };
    if !recursive && rows.is_empty() && unreadable.iter().any(|u| u == rel) {
        rows = conn.q(subtree_sql, crate::args![source.key.clone(), rel, format!("{rel}/")]).await?;
    }
    let (mut gone, mut blocked): (Vec<Uuid>, Vec<Uuid>) = (vec![], vec![]);
    for r in &rows {
        let path = r.s(1);
        if seen.contains(&path) {
            continue;
        }
        if unreadable.iter().any(|u| under(&path, u)) {
            blocked.push(r.uuid(0));
        } else {
            gone.push(r.uuid(0));
        }
    }
    if rel.is_empty() && !gone.is_empty() && seen.is_empty() && unreadable.is_empty() {
        return Err(JobErr::Transient("source root is empty".into()).into());
    }
    if !gone.is_empty() {
        records_state::note_removed(conn, &gone, tzname).await;
        conn.exec("UPDATE assets SET status = 'missing', updated_at = now() WHERE id = ANY(%s)", crate::args![gone.clone()]).await?;
    }
    if !blocked.is_empty() {
        records_state::note_removed(conn, &blocked, tzname).await;
        conn.exec("UPDATE assets SET status = 'inaccessible', updated_at = now() WHERE id = ANY(%s) AND status <> 'inaccessible'", crate::args![blocked.clone()]).await?;
    }
    if bad_names > 0 {
        tracing::warn!("skipped {bad_names} entries whose names are not valid UTF-8 (rename them to show them)");
    }
    Ok(DirResult { queued, seen: seen.len(), missing: gone.len(), inaccessible: blocked.len() })
}
