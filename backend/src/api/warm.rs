//! 로그인 직후·화면을 열 때 뒤에서 미리 계산해 두는 것 (예전 api/warm.py): 폴더 통계와 첫 화면, 월별 장수, 앨범, 지도 격자.
//! 계산은 요청과 같은 함수·같은 캐시를 쓰므로 권한 판정이 달라지지 않는다.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value as J;

use super::{albums, folders, map as map_api, timeline, St};
use crate::config::Source;
use crate::db::{self, RowExt};
use crate::sessions::AppSession;

const WARM_EVERY: f64 = 900.0;
const WARM_DELAY: f64 = 20.0;
const KID_CAP: i64 = 300;
const CHUNK: usize = 20;
const PAUSE: Duration = Duration::from_millis(50);
const CONTENT_CAP: i64 = 150;
const ALBUM_CAP: usize = 30;

struct State {
    last: HashMap<i64, Instant>,
    running: HashSet<i64>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { last: HashMap::new(), running: HashSet::new() }));

/// 인증된 요청에서 부른다. 사용자당 한 번에 하나만, WARM_EVERY 마다 뒤에서 돈다.
pub fn kick(st: &St, s: &AppSession) {
    let uid = s.user_id;
    {
        let mut g = STATE.lock().unwrap();
        if g.running.contains(&uid) || g.last.get(&uid).map(|t| t.elapsed().as_secs_f64() < WARM_EVERY).unwrap_or(false) {
            return;
        }
        g.running.insert(uid);
        g.last.insert(uid, Instant::now());
    }
    let st = st.clone();
    let s = s.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs_f64(WARM_DELAY)).await;
        run(st, s).await;
    });
}

#[allow(dead_code)]
pub fn reset() {
    let mut g = STATE.lock().unwrap();
    g.last.clear();
    g.running.clear();
}

/// 미리 만들 범위: 전체, (only_all 이 아니면) 개인, 공유
pub fn scopes(srcs: &[Source], only_all: bool) -> Vec<Option<Vec<String>>> {
    let mut out = vec![None];
    if only_all {
        return out;
    }
    for shared in [false, true] {
        let keys: Vec<String> = srcs.iter().filter(|s| (s.type_ == "shared") == shared).map(|s| s.key.clone()).collect();
        if !keys.is_empty() {
            out.push(Some(keys));
        }
    }
    out
}

async fn run(st: St, s: AppSession) {
    let uid = s.user_id;
    let t0 = Instant::now();
    let mut step = "grid";
    let r: anyhow::Result<usize> = async {
        let stale = st.settings.authz_list_max_stale_seconds;
        {
            let mut conn = db::get(&st.pool).await?;
            map_api::get_grid(&st.pool, &mut conn, uid, stale, None).await?;
        }
        step = "folders";
        let ents = folders::entry_rows(&st, &s, None).await.map_err(|e| anyhow::anyhow!("http {}", e.status))?;
        let mut ids: Vec<i64> = ents.iter().map(|e| e.0.id).collect();
        {
            let mut conn = db::get(&st.pool).await?;
            let mut layer = ids.clone();
            for _ in 0..2 {
                let rows = if layer.is_empty() {
                    vec![]
                } else {
                    conn.q("SELECT id FROM folders WHERE parent_id = ANY(%s) AND missing_at IS NULL ORDER BY id LIMIT %s", crate::args![layer.clone(), KID_CAP]).await?
                };
                layer = rows.iter().map(|r| r.i64(0)).collect();
                ids.extend(layer.iter().copied());
            }
            for chunk in ids.chunks(CHUNK) {
                folders::stats_for(&mut conn, uid, stale, chunk).await.map_err(|e| anyhow::anyhow!("http {}", e.status))?;
            }
        }
        folder_bodies(&st, &s, &ents.iter().map(|e| e.0.id).collect::<Vec<_>>()).await?;
        step = "months";
        for sk in scopes(&st.settings.sources, false) {
            let conn = db::get(&st.pool).await?;
            timeline::months_for(&conn, &st, uid, sk).await?;
        }
        step = "albums";
        let body = albums::list_body(&st, &s, false).await.map_err(|e| anyhow::anyhow!("http {}", e.status))?;
        if let Some(list) = body["albums"].as_array() {
            for a in list.iter().take(ALBUM_CAP) {
                let (Some(aid), Some(role)) = (a["id"].as_i64(), a["role"].as_str()) else { continue };
                albums::items_body(&st, &s, aid, role, None, None, 120).await.map_err(|e| anyhow::anyhow!("http {}", e.status))?;
                tokio::time::sleep(PAUSE).await;
            }
        }
        step = "grids";
        for sk in scopes(&st.settings.sources, false).into_iter().skip(1) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let mut conn = db::get(&st.pool).await?;
            map_api::get_grid(&st.pool, &mut conn, uid, stale, sk).await?;
        }
        Ok(ids.len())
    }
    .await;
    match r {
        Ok(n) => tracing::info!("warm: user={uid} folders={n} in {:.0}ms", t0.elapsed().as_secs_f64() * 1000.0),
        Err(e) => tracing::warn!("warm failed at {step} ({e})"),
    }
    STATE.lock().unwrap().running.remove(&uid);
}

/// 폴더 첫 화면(전체·개인·공유)과, 시작 폴더 및 그 바로 아래 폴더의 내용 첫 쪽을 기본 정렬로 만들어 둔다.
async fn folder_bodies(st: &St, s: &AppSession, first: &[i64]) -> anyhow::Result<()> {
    for scope in [None, Some("personal"), Some("shared")] {
        let skeys = folders::scope_keys_of(st, scope);
        if scope.is_some() && skeys.as_ref().map(|k| k.is_empty()).unwrap_or(true) {
            continue;
        }
        let key = folders::roots_key(s.user_id, skeys.as_ref());
        if folders::body_get(&key).is_none() {
            let body = folders::roots_body(st, s, skeys.as_ref()).await.map_err(|e| anyhow::anyhow!("http {}", e.status))?;
            if body["complete"] == J::Bool(true) {
                folders::body_put(key, body);
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
    let kids: Vec<i64> = if first.is_empty() {
        vec![]
    } else {
        let conn = db::get(&st.pool).await?;
        conn.q("SELECT id FROM folders WHERE parent_id = ANY(%s) AND missing_at IS NULL ORDER BY id LIMIT %s", crate::args![first.to_vec(), CONTENT_CAP])
            .await?
            .iter()
            .map(|r| r.i64(0))
            .collect()
    };
    for fid in first.iter().chain(kids.iter()).copied() {
        let key = folders::contents_key(s.user_id, fid, 0, 100, "name", "asc", "name", "asc", "all", "all", "", false, None);
        if folders::body_get(&key).is_some() {
            continue;
        }
        match folders::contents_body(st, s, None, fid, 0, 100, "name", "asc", "name", "asc", "all", "all", None, false).await {
            Ok(body) => {
                if body["complete"] == J::Bool(true) {
                    folders::body_put(key, body);
                }
            }
            Err(e) => {
                if e.status != 404 {
                    tracing::warn!("warm folder contents failed ({})", e.status);
                }
                continue;
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
    Ok(())
}
