//! 파생 이미지 캐시 정리 (예전 worker/cleanup.py). 원본 사진은 건드리지 않는다 (DERIVATIVE_ROOT 아래의 파일만 지운다).
//!
//! 지우는 것: 오래된 임시 파일, DB 에 행이 없는 고아 파일, 어떤 자산의 현재 버전에도 해당하지 않는 클립과 파생.
//! 사라진(missing) 자산의 파생은 cache_missing_retention_days 동안 보존한다.
//! 캐시 규격 경로에 맞는 파일만 대상으로 하고, 심볼릭 링크는 따라가지 않으며, DERIVATIVE_ROOT 가 사진 소스와 겹치면 실행하지 않는다.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value as J};

use super::{clip, Stop};
use crate::config::Settings;
use crate::db::{Db, RowExt};
use crate::derivatives as dv;

const TEMP_MAX_AGE: f64 = 3600.0;
const ORPHAN_MIN_AGE: f64 = 3600.0;
const DEAD_GRACE: &str = "1 day";
const BATCH: usize = 500;
const PAUSE: Duration = Duration::from_millis(20);

fn real(p: &str) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p))
}

fn check_root(settings: &Settings) -> anyhow::Result<PathBuf> {
    let root = real(&settings.derivative_root);
    for s in &settings.sources {
        let src = real(&s.root);
        if root == src || root.starts_with(&src) || src.starts_with(&root) {
            anyhow::bail!("UnsafeRoot: derivative root overlaps a photo source");
        }
    }
    Ok(root)
}

/// 일반 파일만 지우고 지운 바이트 수를 돌려준다
fn unlink(p: &Path) -> u64 {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_file() => {
            if std::fs::remove_file(p).is_ok() {
                m.len()
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn age_of(m: &std::fs::Metadata) -> f64 {
    now() - super::mtime_ns(m) as f64 / 1e9
}

/// 루트 아래의 (상대 디렉터리, 파일 이름, 전체 경로) 를 심볼릭 링크를 따라가지 않고 모은다
fn walk(base: &Path, root: &Path, stop: &Stop, f: &mut dyn FnMut(&str, &str, &Path, &std::fs::Metadata)) {
    let mut stack = vec![base.to_path_buf()];
    while let Some(d) = stack.pop() {
        if stop.is_set() {
            return;
        }
        let Ok(it) = std::fs::read_dir(&d) else { continue };
        let rel_dir = d.strip_prefix(root).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let mut files = vec![];
        for e in it.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                files.push(e);
            }
        }
        for e in files {
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if !m.file_type().is_file() {
                continue;
            }
            f(&rel_dir, &e.file_name().to_string_lossy(), &p, &m);
        }
    }
}

async fn sweep_files(conn: &Db, root: &Path, stop: &Stop) -> anyhow::Result<Map<String, J>> {
    let (mut temp, mut orphans, mut freed) = (0u64, 0u64, 0u64);
    let mut cands: Vec<(String, PathBuf)> = Vec::new();
    walk(root, root, stop, &mut |rel_dir, name, full, m| {
        if !dv::shard_dir_ok(rel_dir) {
            return;
        }
        let age = age_of(m);
        if name.starts_with(".tmp-") {
            if age > TEMP_MAX_AGE {
                freed += unlink(full);
                temp += 1;
            }
            return;
        }
        let rel = format!("{rel_dir}/{name}");
        if age >= ORPHAN_MIN_AGE && dv::cache_file_ok(&rel) {
            cands.push((rel, full.to_path_buf()));
        }
    });
    for chunk in cands.chunks(BATCH) {
        let paths: Vec<String> = chunk.iter().map(|c| c.0.clone()).collect();
        let known: HashSet<String> = conn.q("SELECT storage_path FROM derivatives WHERE storage_path = ANY(%s)", crate::args![paths]).await?.iter().map(|r| r.s(0)).collect();
        for (rel, full) in chunk {
            if !known.contains(rel) {
                let f = unlink(full);
                if f > 0 || std::fs::symlink_metadata(full).is_err() {
                    orphans += 1;
                    freed += f;
                }
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
    let mut m = Map::new();
    m.insert("temp_removed".into(), json!(temp));
    m.insert("orphans_removed".into(), json!(orphans));
    m.insert("freed_bytes".into(), json!(freed));
    Ok(m)
}

async fn collect_live_keys(conn: &Db, settings: &Settings, stop: &Stop) -> anyhow::Result<i64> {
    conn.batch("CREATE TEMP TABLE IF NOT EXISTS live_keys (cache_key text NOT NULL); TRUNCATE live_keys").await?;
    let mut last: Option<uuid::Uuid> = None;
    let mut total = 0i64;
    while !stop.is_set() {
        let rows = conn
            .qn(
                "SELECT id, source_key, relative_path, media_type, file_size, mtime_ns, file_ino, motion_status FROM assets \
                 WHERE (%(last)s::uuid IS NULL OR id > %(last)s::uuid) \
                 AND NOT (status = 'missing' AND updated_at < now() - make_interval(days => %(days)s)) ORDER BY id LIMIT 2000",
                vec![("last", last.into()), ("days", settings.cache_missing_retention_days.into())],
            )
            .await?;
        if rows.is_empty() {
            break;
        }
        let mut keys: Vec<String> = Vec::new();
        for r in &rows {
            let (Some(size), Some(mt)) = (r.oi64(4), r.oi64(5)) else { continue };
            let kind = r.s(3);
            if let Some(specs) = dv::specs(&kind) {
                for sp in specs {
                    keys.push(dv::cache_key(&r.s(1), r.oi64(6), &r.s(2), size, mt, sp));
                }
            }
            if kind == "video" || (kind == "image" && r.os(7).as_deref() == Some("supported")) {
                keys.push(clip::key_for(&r.s(1), r.oi64(6), &r.s(2), size, mt));
            }
        }
        conn.exec("INSERT INTO live_keys (cache_key) SELECT unnest(%s::text[])", crate::args![keys.clone()]).await?;
        total += keys.len() as i64;
        last = rows.last().map(|r| r.uuid(0));
    }
    conn.batch("CREATE INDEX IF NOT EXISTS live_keys_idx ON live_keys (cache_key); ANALYZE live_keys").await?;
    Ok(total)
}

async fn remove_dead_versions(conn: &Db, root: &Path, stop: &Stop) -> anyhow::Result<Map<String, J>> {
    let (mut rows_n, mut files, mut freed) = (0u64, 0u64, 0u64);
    let mut last_id = 0i64;
    while !stop.is_set() {
        let rows = conn
            .q(
                &format!(
                    "SELECT d.id, d.storage_path FROM derivatives d WHERE d.id > %s AND d.status IN ('ready', 'failed', 'queued') \
                     AND d.updated_at < now() - interval '{DEAD_GRACE}' \
                     AND NOT EXISTS (SELECT 1 FROM live_keys l WHERE l.cache_key = d.cache_key) ORDER BY d.id LIMIT %s"
                ),
                crate::args![last_id, BATCH as i64],
            )
            .await?;
        if rows.is_empty() {
            break;
        }
        last_id = rows.last().map(|r| r.i64(0)).unwrap_or(last_id);
        for r in &rows {
            let rel = r.s(1);
            if !dv::cache_file_ok(&rel) {
                continue;
            }
            let f = unlink(&root.join(&rel));
            if f > 0 {
                files += 1;
                freed += f;
            }
        }
        let ids: Vec<i64> = rows.iter().map(|r| r.i64(0)).collect();
        let n = conn
            .exec(&format!("DELETE FROM derivatives WHERE id = ANY(%s) AND status <> 'processing' AND updated_at < now() - interval '{DEAD_GRACE}'"), crate::args![ids])
            .await?;
        rows_n += n as u64;
        tokio::time::sleep(PAUSE).await;
    }
    let mut m = Map::new();
    m.insert("dead_rows".into(), json!(rows_n));
    m.insert("dead_files".into(), json!(files));
    m.insert("freed_bytes".into(), json!(freed));
    Ok(m)
}

async fn sweep_clips(conn: &Db, root: &Path, stop: &Stop) -> anyhow::Result<Map<String, J>> {
    let (mut removed, mut bytes) = (0u64, 0u64);
    let base = root.join("clip");
    let mut m = Map::new();
    if base.is_dir() {
        let mut cands: Vec<(String, PathBuf)> = Vec::new();
        walk(&base, root, stop, &mut |rel_dir, name, full, md| {
            if !re!(r"^clip/[0-9a-f]{2}/[0-9a-f]{2}$").is_match(rel_dir) {
                return;
            }
            let age = age_of(md);
            if re!(r"^[0-9a-f]{64}\.mp4\.\d+\.(tmp|seg)$").is_match(name) {
                if age > TEMP_MAX_AGE {
                    bytes += unlink(full);
                    removed += 1;
                }
            } else if re!(r"^[0-9a-f]{64}\.mp4(\.fail)?$").is_match(name) && age >= 86400.0 {
                cands.push((name[..64].to_string(), full.to_path_buf()));
            }
        });
        if !stop.is_set() {
            for chunk in cands.chunks(BATCH) {
                let ks: Vec<String> = chunk.iter().map(|c| c.0.clone()).collect();
                let live: HashSet<String> = conn.q("SELECT cache_key FROM live_keys WHERE cache_key = ANY(%s)", crate::args![ks]).await?.iter().map(|r| r.s(0)).collect();
                for (k, full) in chunk {
                    if !live.contains(k) {
                        let f = unlink(full);
                        if f > 0 || std::fs::symlink_metadata(full).is_err() {
                            removed += 1;
                            bytes += f;
                        }
                    }
                }
                tokio::time::sleep(PAUSE).await;
            }
        }
    }
    m.insert("clips_removed".into(), json!(removed));
    m.insert("clip_bytes".into(), json!(bytes));
    Ok(m)
}

pub async fn run(conn: &Db, settings: &Settings, stop: &Stop) -> anyhow::Result<J> {
    let root = check_root(settings)?;
    if !root.is_dir() {
        return Ok(json!({"skipped": 1}));
    }
    let mut result = sweep_files(conn, &root, stop).await?;
    let live = collect_live_keys(conn, settings, stop).await?;
    if !stop.is_set() {
        let dead = remove_dead_versions(conn, &root, stop).await?;
        for (k, v) in dead {
            result.insert(k, v);
        }
        for (k, v) in sweep_clips(conn, &root, stop).await? {
            result.insert(k, v);
        }
    }
    result.insert("live_keys".into(), json!(live));
    tracing::info!("cache cleanup {}", J::Object(result.clone()));
    Ok(J::Object(result))
}
