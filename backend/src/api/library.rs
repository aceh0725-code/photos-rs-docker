//! 사용자 새로고침(폴더 대조 요청)과 속도 측정.
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::LazyLock;
use std::time::Instant;

use axum::body::Body;
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use futures::StreamExt;
use serde_json::json;

use crate::jobs::{self, Enq};
use crate::web::*;

/// 마지막으로 화면이 API 를 부른 시각 (유닉스 초). 아무도 안 쓰는 동안 배경 작업을 쉬게 하는 데 쓴다.
pub static LAST_ACTIVITY: AtomicI64 = AtomicI64::new(0);

pub fn touch() {
    LAST_ACTIVITY.store(chrono::Utc::now().timestamp(), Ordering::Relaxed);
}

/// 최근 secs 초 안에 누가 앱을 썼나
pub fn active_within(secs: i64) -> bool {
    chrono::Utc::now().timestamp() - LAST_ACTIVITY.load(Ordering::Relaxed) <= secs
}

pub fn routes() -> Router {
    Router::new()
        .route("/api/library/refresh", post(refresh))
        .route("/api/speedtest/down", get(down))
        .route("/api/speedtest/up", post(up))
}

/// 새로고침: worker 에 폴더 대조를 한 번 맡긴다 (사진 폴더를 읽는 건 worker 뿐). 1분에 한 번까지만 실제로 읽는다.
async fn refresh(ctx: Ctx) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let conn = ctx.db().await?;
    ctx.require_session(&conn).await?;
    jobs::enqueue(&conn, "reconcile", "reconcile", json!({}), Enq { priority: 5, requeue_running: false, ..Default::default() }).await?;
    Ok(json_with(&json!({"queued": true}), &[("Cache-Control", "no-store")]))
}

const MB: usize = 1024 * 1024;
/// 압축되지 않는 1MB 덩어리 (한 번만 만든다)
static NOISE: LazyLock<bytes::Bytes> = LazyLock::new(|| {
    use rand::RngCore;
    let mut v = vec![0u8; MB];
    rand::thread_rng().fill_bytes(&mut v);
    bytes::Bytes::from(v)
});

/// 내려받기 속도: ?mb=N (1~100) 만큼 의미 없는 바이트를 보낸다. 디스크를 읽지 않는다.
async fn down(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    ctx.require_session(&conn).await?;
    drop(conn);
    let mb = ctx.q("mb").and_then(|v| v.parse::<usize>().ok()).unwrap_or(10).clamp(1, 100);
    let chunk = NOISE.clone();
    let stream = futures::stream::iter((0..mb).map(move |_| Ok::<_, std::io::Error>(chunk.clone())));
    Ok(Response::builder()
        .status(200)
        .header("Content-Type", "application/octet-stream")
        .header("Content-Length", mb * MB)
        .header("Cache-Control", "no-store")
        .body(Body::from_stream(stream))
        .unwrap())
}

/// 올리기 속도: 받은 바이트를 세기만 하고 버린다 (최대 200MB). 서버가 잰 시간도 돌려준다.
async fn up(ctx: Ctx, body: Body) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?;
    }
    let t0 = Instant::now();
    let mut n: usize = 0;
    let mut s = body.into_data_stream();
    while let Some(c) = s.next().await {
        let c = c.map_err(|_| ApiError::new(400, "upload interrupted"))?;
        n += c.len();
        if n > 200 * MB {
            return Err(ApiError::new(413, "too large"));
        }
    }
    Ok(json_with(&json!({"bytes": n, "ms": t0.elapsed().as_secs_f64() * 1000.0}), &[("Cache-Control", "no-store")]))
}

