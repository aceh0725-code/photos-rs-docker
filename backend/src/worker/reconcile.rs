//! 이벤트 감시(inotify)가 놓친 변경을 따라잡는 보정 (예전 worker/reconcile.py).
//!
//! - 증분 보정: DB 에 있는 폴더를 각각 stat 해서 mtime 이 달라진 폴더만 얕게(직접 항목만) 대조한다.
//! - 전체 보정: 소스 루트부터 재귀 sync_dir 를 낮은 우선순위로 등록한다.
use serde_json::{json, Value as J};

use super::{full_path, mtime_ns, sync};
use crate::config::{Settings, Source};
use crate::db::{Db, RowExt};
use crate::jobs::{self, Enq};

const FULL_RECONCILE_PRIORITY: i64 = -20;

async fn enqueue_dir(conn: &Db, job_type: &str, source: &Source, rel: &str, priority: i64) -> anyhow::Result<()> {
    jobs::enqueue(conn, job_type, &format!("{job_type}:{}:{rel}", source.key), json!({"source_key": source.key, "relative_path": rel}), Enq { priority, ..Default::default() })
        .await?;
    Ok(())
}

pub async fn incremental(conn: &Db, settings: &Settings) -> anyhow::Result<J> {
    let (mut folders, mut changed, mut gone, mut initial, mut unavailable) = (0, 0, 0, 0, 0);
    for source in &settings.sources {
        let ok = full_path(source, "").map(|p| p.is_dir()).unwrap_or(false);
        if !ok {
            tracing::warn!("source root unavailable; skipping reconcile source={}", source.key);
            unavailable += 1;
            continue;
        }
        let rows = conn.q("SELECT relative_path, mtime_ns, dirty FROM folders WHERE source_key = %s AND missing_at IS NULL", crate::args![source.key.clone()]).await?;
        if rows.is_empty() {
            enqueue_dir(conn, "sync_dir", source, "", sync::SCAN_JOB_PRIORITY).await?;
            initial += 1;
            continue;
        }
        for r in &rows {
            folders += 1;
            let rel = r.s(0);
            let Ok(p) = full_path(source, &rel) else { continue };
            let st = match std::fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => continue,
                Err(_) => {
                    enqueue_dir(conn, "sync_dir", source, &rel, sync::SCAN_JOB_PRIORITY).await?;
                    gone += 1;
                    continue;
                }
            };
            if r.bool(2) || Some(mtime_ns(&st)) != r.oi64(1) {
                enqueue_dir(conn, "sync_folder", source, &rel, sync::SCAN_JOB_PRIORITY).await?;
                changed += 1;
            }
        }
    }
    // 날짜가 틀어져(예: 2185년) 저장된 사진만 다시 계산한다 (DB 만 보고, 해당 파일만 읽는다).
    let mut redate = 0;
    let bad = conn
        .q(
            "SELECT source_key, relative_path FROM assets WHERE status IN ('active', 'processing') AND \
             (effective_time < '1990-01-01' OR effective_time >= date_trunc('year', now()) + interval '2 years') LIMIT 5000",
            crate::args![],
        )
        .await?;
    for r in &bad {
        jobs::enqueue(
            conn,
            "sync_path",
            &format!("sync_path:{}:{}", r.s(0), r.s(1)),
            json!({"source_key": r.s(0), "relative_path": r.s(1)}),
            Enq { priority: sync::SCAN_JOB_PRIORITY, ..Default::default() },
        )
        .await?;
        redate += 1;
    }
    Ok(json!({"folders": folders, "changed": changed, "gone": gone, "initial": initial, "unavailable": unavailable, "redate": redate}))
}

pub async fn full(conn: &Db, settings: &Settings) -> anyhow::Result<J> {
    for source in &settings.sources {
        enqueue_dir(conn, "sync_dir", source, "", FULL_RECONCILE_PRIORITY).await?;
    }
    Ok(json!({"sources": settings.sources.len()}))
}
