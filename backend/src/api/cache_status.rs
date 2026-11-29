//! 설정 화면: 사용자별 썸네일 캐시 생성 상태 (예전 api/cache_status.py).
//! 같은 파일이 권한이 겹치는 여러 폴더로 색인되어 있으면 한 장으로 센다.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use axum::routing::get;
use axum::Router;
use serde_json::{json, Map, Value as J};

use crate::db::{self, RowExt};
use crate::web::*;

const MINE: &str = "SELECT a.id, a.source_key, a.status, a.filename, coalesce(a.file_size, 0) AS fsize, \
CASE WHEN a.file_ino IS NOT NULL \
     THEN coalesce(a.file_dev, 0)::text || ':' || a.file_ino::text || ':' || coalesce(a.file_size, 0)::text || ':' || coalesce(a.mtime_ns, 0)::text \
     ELSE a.id::text END AS gk \
FROM assets a \
JOIN user_folder_access u ON u.folder_id = a.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE a.status IN ('active', 'processing') AND a.media_type IN ('image', 'video')";

/// 종류 분류(막대 색): RAW(확장자) / 라이브 포토(움직이는 사진·그 짝 영상) / 360도(가로세로 2:1 큰 사진, 메타데이터가 아니라 비율로 추정) / 동영상 / 사진
const CAT: &str = "CASE WHEN a.media_type = 'video' THEN (CASE WHEN EXISTS (SELECT 1 FROM assets p WHERE p.motion_asset_id = a.id) THEN 'live' ELSE 'video' END) \
     WHEN a.motion_status = 'supported' AND (a.motion_source = 'embedded_range' OR a.motion_asset_id IS NOT NULL) THEN 'live' \
     WHEN lower(reverse(split_part(reverse(a.filename), '.', 1))) IN ('dng','cr2','cr3','nef','nrw','arw','srf','sr2','orf','rw2','raf','pef','3fr','erf','kdc','mrw','x3f','srw') THEN 'raw' \
     WHEN a.width >= 3000 AND a.height > 0 AND a.width::float8 / a.height BETWEEN 1.95 AND 2.05 THEN 'pano360' \
     ELSE 'photo' END";

const TTL: f64 = 15.0;

static CACHE: LazyLock<Mutex<HashMap<i64, (Instant, J)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static BUSY: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub fn routes() -> Router {
    Router::new().route("/api/cache/status", get(status))
}

async fn compute(pool: &deadpool_postgres::Pool, uid: i64, stale: f64) -> anyhow::Result<J> {
    let p = || vec![("uid", uid.into()), ("stale", stale.into())];
    let conn = db::get(pool).await?;
    let groups = format!(
        "WITH mine AS ({MINE}), \
         grp AS (SELECT gk, min(source_key) AS src, bool_or(status = 'active') AS done, max(fsize) AS fsize FROM mine GROUP BY gk) \
         SELECT src, count(*), count(*) FILTER (WHERE done), coalesce(sum(fsize), 0)::bigint FROM grp GROUP BY src ORDER BY src"
    );
    let running = format!(
        "WITH mine AS ({MINE}) SELECT m.filename FROM jobs j JOIN mine m ON m.id::text = j.payload->>'asset_id' \
         WHERE j.job_type = 'derive' AND j.status = 'running' AND coalesce(j.payload->>'part', 'thumb') <> 'large' LIMIT 1"
    );
    let mine_k = MINE.replacen("SELECT a.id,", &format!("SELECT a.id, {CAT} AS cat,"), 1);
    let kinds_sql = format!(
        "WITH mine AS ({mine_k}), \
         grp AS (SELECT gk, min(source_key) AS src, min(cat) AS cat, max(fsize) AS fsize FROM mine GROUP BY gk) \
         SELECT src, cat, count(*), coalesce(sum(fsize), 0)::bigint FROM grp GROUP BY src, cat"
    );
    let krows = conn.qn(&kinds_sql, p()).await?;
    let mut kinds_all: Map<String, J> = Map::new();
    let mut kinds_src: HashMap<String, Map<String, J>> = HashMap::new();
    for r in &krows {
        let (src, cat, n, sz) = (r.s(0), r.s(1), r.i64(2), r.i64(3));
        let e = kinds_all.entry(cat.clone()).or_insert_with(|| json!({"count": 0, "size": 0}));
        let (c0, s0) = (e["count"].as_i64().unwrap_or(0), e["size"].as_i64().unwrap_or(0));
        *e = json!({"count": c0 + n, "size": s0 + sz});
        kinds_src.entry(src).or_default().insert(cat, json!({"count": n, "size": sz}));
    }
    let rows = conn.qn(&groups, p()).await?;
    let run = conn.qn1(&running, p()).await?;
    let sizes = conn.q("SELECT derivative_type, coalesce(sum(file_size), 0)::bigint, count(*) FROM derivatives WHERE status = 'ready' GROUP BY 1", vec![]).await?;
    let mut bytes = Map::new();
    for r in &sizes {
        bytes.insert(r.s(0), json!({"size": r.i64(1), "count": r.i64(2)}));
    }
    let out = json!({
        "total": rows.iter().map(|r| r.i64(1)).sum::<i64>(),
        "done": rows.iter().map(|r| r.i64(2)).sum::<i64>(),
        "processing": run.map(|r| r.v(0).to_json()).unwrap_or(J::Null),
        "sources": rows.iter().map(|r| json!({"name": r.s(0), "total": r.i64(1), "done": r.i64(2), "bytes": r.i64(3), "kinds": kinds_src.get(&r.s(0)).cloned().unwrap_or_default()})).collect::<Vec<_>>(),
        "bytes": bytes,
        "kinds": kinds_all,
    });
    CACHE.lock().unwrap().insert(uid, (Instant::now(), out.clone()));
    Ok(out)
}

async fn status(ctx: Ctx) -> ApiResult {
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let uid = s.user_id;
    let stale = ctx.st.settings.authz_list_max_stale_seconds;
    let hit = CACHE.lock().unwrap().get(&uid).cloned();
    if let Some((t, _)) = &hit {
        if t.elapsed().as_secs_f64() >= TTL && BUSY.lock().unwrap().insert(uid) {
            let pool = ctx.st.pool.clone();
            tokio::spawn(async move {
                let _ = compute(&pool, uid, stale).await;
                BUSY.lock().unwrap().remove(&uid);
            });
        }
    }
    let mut out = match hit {
        Some((_, v)) => v,
        None => compute(&ctx.st.pool, uid, stale).await?,
    };
    // 0.82.2: 폴더별 현황은 폴더 탭과 같은 이름표(homes/<아이디>, photo, library)로 보이고, 이 계정이 들어갈 수 있는 맨 위 폴더는 사진이 없어도 줄을 둔다
    // (예전에는 사진이 없는 library 가 목록에서 빠져 있었다). 숫자는 이 계정이 권한을 가진 사진·동영상 기준 그대로다.
    let entries: Vec<String> = super::folders::entry_rows(&ctx.st, &s, None).await.map(|v| v.into_iter().map(|r| r.1.key).collect()).unwrap_or_default();
    let all = &ctx.st.settings.sources;
    if let Some(arr) = out["sources"].as_array_mut() {
        for k in &entries {
            if !arr.iter().any(|x| x["name"].as_str() == Some(k.as_str())) {
                arr.push(json!({"name": k, "total": 0, "done": 0, "bytes": 0, "kinds": {}}));
            }
        }
        for x in arr.iter_mut() {
            let key = x["name"].as_str().unwrap_or_default().to_string();
            if let Some(src) = all.iter().find(|y| y.key == key) {
                x["label"] = json!(super::folders::path_label(src, &s.account));
                x["place"] = json!(if src.local { "app" } else if src.type_ == "shared" { "shared" } else { "nas" });
            }
        }
        // 폴더 탭과 같은 순서: 시놀로지 개인, 앱 폴더, 공유 폴더 (같은 종류끼리는 원래 순서)
        arr.sort_by_key(|x| match x["place"].as_str() { Some("shared") => 2, Some("app") => 1, _ => 0 });
    }
    Ok(json_with(&out, &[("Cache-Control", "private, no-store")]))
}
