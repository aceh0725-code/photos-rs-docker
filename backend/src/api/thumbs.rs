//! 썸네일 여러 장을 요청 한 번에 (GET /api/thumbs?size=320&ids=a,b,c).
//!
//! 화면에 보이는 칸을 한 번에 받는다: 권한·DB 조회를 한 번씩만 하고, 파일은 동시에 읽어 준비되는 대로 흘려보낸다.
//! 한 번 보낸 썸네일은 api 메모리에 둔다 (THUMB_RAM_MB, 기본 192MB): 같은 사진을 다시 보면 디스크를 읽지 않는다.
//!
//! 응답은 칸마다 [id 16바이트][상태 1][형식 1][길이 4 (big endian)][데이터] 를 이어 붙인 것.
//! 상태 0 = 데이터 있음, 1 = 아직 만드는 중 (개별 주소로 다시 받기), 2 = 없음·권한 없음.
//! 형식 0 = jpeg, 1 = webp.
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{LazyLock, Mutex};

use axum::body::{Body, Bytes};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use futures::StreamExt;
use serde_json::json;
use uuid::Uuid;

use super::media::{folder_allowed, pick_spec, thumb_sizes, Pick, INTERACTIVE_PRIORITY};
use crate::db::RowExt;
use crate::derivatives as dv;
use crate::jobs::{self, Enq};
use crate::stream as st;
use crate::web::*;

const MAX_IDS: usize = 120;
const READ_PARALLEL: usize = 12;

pub fn routes() -> Router {
    Router::new().route("/api/thumbs", get(thumbs))
}

// ---------------------------------------------------------------- 메모리 캐시

struct Ram {
    map: HashMap<String, (Bytes, bool)>,
    order: VecDeque<String>,
    bytes: usize,
    cap: usize,
}

static RAM: LazyLock<Mutex<Ram>> = LazyLock::new(|| {
    let mb: usize = std::env::var("THUMB_RAM_MB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(256);
    Mutex::new(Ram { map: HashMap::new(), order: VecDeque::new(), bytes: 0, cap: mb * 1024 * 1024 })
});

pub fn ram_get(k: &str) -> Option<Bytes> {
    let mut r = RAM.lock().ok()?;
    let e = r.map.get_mut(k)?;
    e.1 = true; // 다시 본 것은 비울 때 한 번 더 남긴다
    Some(e.0.clone())
}

/// 넣을 자리가 없으면 false (미리 채우기는 여기서 멈춘다)
pub fn ram_put(k: &str, b: &Bytes, evict: bool) -> bool {
    let Ok(mut r) = RAM.lock() else { return false };
    if r.cap == 0 || b.len() > r.cap / 8 {
        return false;
    }
    if r.map.contains_key(k) {
        return true;
    }
    if !evict && r.bytes + b.len() > r.cap {
        return false;
    }
    r.bytes += b.len();
    r.map.insert(k.to_string(), (b.clone(), false));
    r.order.push_back(k.to_string());
    // 오래된 것부터 비우되, 그 사이 다시 본 것은 한 번 건너뛴다
    let mut spins = r.order.len();
    while r.bytes > r.cap && spins > 0 {
        spins -= 1;
        let Some(old) = r.order.pop_front() else { break };
        let hit = r.map.get(&old).map(|e| e.1);
        match hit {
            Some(true) => {
                if let Some(e) = r.map.get_mut(&old) {
                    e.1 = false;
                }
                r.order.push_back(old);
            }
            Some(false) => {
                if let Some((v, _)) = r.map.remove(&old) {
                    r.bytes -= v.len();
                }
            }
            None => {}
        }
    }
    true
}

/// api 를 켤 때 그리드 썸네일(480, 최근 것부터)을 메모리에 채운다: 그 뒤로는 어디로 뛰어도 디스크를 읽지 않는다.
/// THUMB_PREWARM=0 이면 끈다. 한도(THUMB_RAM_MB)의 90% 까지만 채운다.
pub async fn prewarm(st: super::St) {
    if std::env::var("THUMB_PREWARM").map(|v| v.trim() == "0").unwrap_or(false) {
        return;
    }
    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
    let cap = ram_stats().2;
    let Ok(conn) = crate::db::get(&st.pool).await else { return };
    let rows = match conn
        .q(
            "SELECT cache_key, storage_path FROM derivatives WHERE derivative_type = 'thumb' AND target_width = 480 AND status = 'ready' \
             ORDER BY created_at DESC",
            crate::args![],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => return,
    };
    drop(conn);
    let t0 = std::time::Instant::now();
    let mut n = 0usize;
    for r in rows {
        if ram_stats().1 > cap / 10 * 9 {
            break;
        }
        let Some(p) = dv::resolve_cache_path(&st.settings.derivative_root, &r.s(1)) else { continue };
        if let Ok(v) = tokio::fs::read(&p).await {
            if !ram_put(&r.s(0), &Bytes::from(v), false) {
                break;
            }
            n += 1;
        }
    }
    let (_, b, _) = ram_stats();
    tracing::info!("thumb prewarm: {n} thumbs, {} MB in {:.1}s", b / 1048576, t0.elapsed().as_secs_f64());
}

/// 진단용: (장 수, 바이트, 한도)
pub fn ram_stats() -> (usize, usize, usize) {
    RAM.lock().map(|r| (r.map.len(), r.bytes, r.cap)).unwrap_or((0, 0, 0))
}

// ---------------------------------------------------------------- 응답

fn frame(id: &Uuid, status: u8, webp: bool, data: &[u8]) -> Bytes {
    let mut v = Vec::with_capacity(22 + data.len());
    v.extend_from_slice(id.as_bytes());
    v.push(status);
    v.push(webp as u8);
    v.extend_from_slice(&(data.len() as u32).to_be_bytes());
    v.extend_from_slice(data);
    Bytes::from(v)
}

struct Want {
    id: Uuid,
    key: String,
    webp: bool,
}

async fn thumbs(ctx: Ctx) -> ApiResult {
    let size = ctx.q_int("size", 320)?;
    if !thumb_sizes().contains(&size) {
        return Err(ApiError::new(400, "bad size"));
    }
    let mut ids: Vec<Uuid> = Vec::new();
    let mut seen = HashSet::new();
    for p in ctx.q("ids").unwrap_or_default().split(',') {
        if let Ok(u) = Uuid::parse_str(p.trim()) {
            if seen.insert(u) {
                ids.push(u);
            }
        }
    }
    if ids.is_empty() || ids.len() > MAX_IDS {
        return Err(ApiError::new(400, "ids"));
    }
    let conn = ctx.db().await?;
    let session = ctx.require_session(&conn).await?;
    let rows = conn
        .q(
            "SELECT id, folder_id, source_key, relative_path, media_type, file_size, mtime_ns, file_ino, status FROM assets WHERE id = ANY(%s)",
            crate::args![ids.clone()],
        )
        .await?;
    // 폴더마다 한 번만 권한을 본다
    let mut fok: HashMap<i64, bool> = HashMap::new();
    for r in &rows {
        let f = r.oi64(1).unwrap_or(0);
        if !fok.contains_key(&f) {
            let ok = folder_allowed(&ctx, &conn, &session, f).await?;
            fok.insert(f, ok);
        }
    }
    let mut out: Vec<Bytes> = Vec::new();
    let mut wants: Vec<Want> = Vec::new();
    let mut found: HashSet<Uuid> = HashSet::new();
    for r in &rows {
        let id = r.uuid(0);
        found.insert(id);
        let kind = r.s(4);
        let ok = fok.get(&r.oi64(1).unwrap_or(0)).copied().unwrap_or(false);
        let (Some(fsz), Some(mt)) = (r.oi64(5), r.oi64(6)) else {
            out.push(frame(&id, 2, false, &[]));
            continue;
        };
        if !ok || !st::VISIBLE_STATUSES.contains(&r.s(8).as_str()) || dv::specs(&kind).is_none() {
            out.push(frame(&id, 2, false, &[]));
            continue;
        }
        let spec = pick_spec(Pick::Thumb(size), &kind);
        let key = dv::cache_key(&r.s(2), r.oi64(7), &r.s(3), fsz, mt, &spec);
        let webp = dv::is_webp(&spec);
        if let Some(b) = ram_get(&key) {
            out.push(frame(&id, 0, webp, &b));
        } else {
            wants.push(Want { id, key, webp });
        }
    }
    for id in &ids {
        if !found.contains(id) {
            out.push(frame(id, 2, false, &[]));
        }
    }
    // 디스크에서 읽을 것: 저장 위치를 한 번에 찾는다
    let mut paths: HashMap<String, String> = HashMap::new();
    if !wants.is_empty() {
        let keys: Vec<String> = wants.iter().map(|w| w.key.clone()).collect();
        let s = &ctx.st.settings;
        for r in conn.q("SELECT cache_key, storage_path FROM derivatives WHERE cache_key = ANY(%s) AND status = 'ready'", crate::args![keys.clone()]).await? {
            if let Some(p) = dv::resolve_cache_path(&s.derivative_root, &r.s(1)) {
                paths.insert(r.s(0), p);
            }
        }
        conn.exec(
            "UPDATE derivatives SET last_accessed_at = now() WHERE cache_key = ANY(%s) AND \
             (last_accessed_at IS NULL OR last_accessed_at < now() - interval '1 hour')",
            crate::args![keys],
        )
        .await?;
    }
    let mut disk: Vec<(Uuid, String, bool, String)> = Vec::new();
    for w in wants {
        match paths.remove(&w.key) {
            Some(p) => disk.push((w.id, w.key, w.webp, p)),
            None => {
                // 아직 없다: 만들기를 맡기고, 화면은 개별 주소로 기다린다
                let aid = w.id.to_string();
                jobs::enqueue(&conn, "derive", &format!("derive:{aid}"), json!({"asset_id": aid}), Enq { priority: INTERACTIVE_PRIORITY, requeue_running: false, ..Default::default() })
                    .await?;
                out.push(frame(&w.id, 1, w.webp, &[]));
            }
        }
    }
    drop(conn);
    let head = futures::stream::iter(out.into_iter().map(Ok::<Bytes, std::io::Error>));
    let reads = futures::stream::iter(disk)
        .map(|(id, key, webp, path)| async move {
            match tokio::fs::read(&path).await {
                Ok(v) => {
                    let b = Bytes::from(v);
                    ram_put(&key, &b, true);
                    frame(&id, 0, webp, &b)
                }
                Err(_) => frame(&id, 1, webp, &[]),
            }
        })
        .buffer_unordered(READ_PARALLEL)
        .map(Ok::<Bytes, std::io::Error>);
    let body = Body::from_stream(head.chain(reads));
    let r = Response::builder()
        .status(200)
        .header("Content-Type", "application/octet-stream")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Thumb-Ram", {
            let (n, b, c) = ram_stats();
            format!("{n},{},{}", b / 1048576, c / 1048576)
        })
        .body(body)
        .unwrap();
    Ok(r)
}
