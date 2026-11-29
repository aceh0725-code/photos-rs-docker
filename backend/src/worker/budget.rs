//! 사진을 풀 때 쓰는 메모리 예산 (DS918+ 4GB).
//!
//! DERIVE_MEM_MB 의 뜻
//! - 실제 메모리(RSS) 상한이 **아니다**. 디코딩을 시작하기 전에 "이 사진을 풀면 대략 이만큼 쓴다"는 어림값을
//!   빌려 가고, 동시에 빌려 간 합이 이 값을 넘지 않게 순서를 세우는 **어림 예산**이다.
//! - 어림이 실제보다 작으면 그만큼 더 쓴다. 그래서 어림은 파일 머리(형식·크기·색 형식)로 디코딩 방식대로 잡고
//!   (imaging::plan_memory), DERIVE_MEM_TRACE=1 로 어림과 실제 사용량을 로그에 남겨 맞는지 확인한다.
//!   마지막 안전판은 컨테이너 mem_limit 이다.
//!
//! 나누는 방식
//! - 화면 몫(DERIVE_RESERVE_MB, 기본 예산의 1/4): 배경 작업은 이 몫을 쓰지 않는다.
//!   화면이 기다리는 작업(우선순위가 화면 요청인 작업. 배경 줄이 집어 와도 마찬가지)은 이 몫과 배경이 비운 자리를 모두 쓴다.
//! - 화면 작업이 기다리는 동안에는 새 배경 작업이 들어오지 않는다. 화면 작업은 배경 대기열 뒤에 서지 않는다.
//! - 배경 작업끼리는 도착 순서대로 (큰 사진이 작은 사진들에 계속 밀리지 않게).
//!
//! 예산보다 큰 사진 한 장
//! - 어림이 DERIVE_MAX_SINGLE_MB(기본 640MB) 이하면 혼자 돈다: 배경이면 배경 몫 전체, 화면이면 남은 예산 전체를 잡는다.
//! - 그보다 크면 풀지 않고 too_large_for_memory 로 실패시킨다 (풀면 컨테이너 1GB 를 넘겨 worker 가 죽는다).
//! - 그래서 디코딩 메모리의 최악은 (배경 큰 사진 1장의 실제 사용량) + (화면 몫) 이다. 기본값이면 약 640 + 96MB.
//!
//! 빌린 몫은 MemGuard 가 버려질 때(정상 끝, 오류, panic, 기다리던 future 취소) 돌아간다.
use std::cell::Cell;
use std::sync::{LazyLock, Mutex};

use tokio::sync::Notify;

fn env_n(name: &str, default: u32) -> u32 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub total: u32,
    pub reserve: u32,
    pub max_single: u32,
}

impl Limits {
    pub fn from_env() -> Limits {
        let total = env_n("DERIVE_MEM_MB", 384).max(64);
        let reserve = env_n("DERIVE_RESERVE_MB", total / 4).clamp(16, total / 2);
        let max_single = env_n("DERIVE_MAX_SINGLE_MB", 640).max(total);
        Limits { total, reserve, max_single }
    }
    fn bg_cap(&self) -> u32 {
        self.total - self.reserve
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct State {
    pub used: u32,
    pub bg_used: u32,
    pub inter_used: u32,
    pub inter_wait: u32,
    pub running: u32,
}

/// 예산 하나 (테스트는 따로 만들어 쓴다)
pub struct Budget {
    pub lim: Limits,
    st: Mutex<State>,
    notify: Notify,
    bg_queue: tokio::sync::Mutex<()>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TooLarge {
    pub mb: u32,
    pub max: u32,
}

pub struct MemGuard<'a> {
    b: &'a Budget,
    charged: u32,
    inter: bool,
    /// 빌릴 때 낸 어림값 (MB, 잘라 내기 전)
    pub estimate: u32,
    /// 빌릴 때 혼자였는지 (DERIVE_MEM_TRACE 의 실제 사용량이 이 작업만의 것인지)
    pub alone: bool,
}

impl MemGuard<'_> {
    pub fn charged(&self) -> u32 {
        self.charged
    }
}

impl Drop for MemGuard<'_> {
    fn drop(&mut self) {
        {
            let mut s = self.b.st.lock().unwrap_or_else(|e| e.into_inner());
            s.used -= self.charged;
            s.running -= 1;
            if self.inter {
                s.inter_used -= self.charged;
            } else {
                s.bg_used -= self.charged;
            }
        }
        self.b.notify.notify_waiters();
    }
}

/// 화면 작업이 기다리는 중이라는 표시. 기다리던 future 가 버려져도 수가 돌아온다.
struct InterWait<'a>(&'a Budget);
impl Drop for InterWait<'_> {
    fn drop(&mut self) {
        self.0.st.lock().unwrap_or_else(|e| e.into_inner()).inter_wait -= 1;
        self.0.notify.notify_waiters();
    }
}

impl Budget {
    pub fn new(lim: Limits) -> Budget {
        Budget { lim, st: Mutex::new(State::default()), notify: Notify::new(), bg_queue: tokio::sync::Mutex::new(()) }
    }

    pub fn state(&self) -> State {
        *self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 실제로 잡을 양. 몫보다 크면 혼자 돌 만큼으로 자른다.
    fn charge(&self, mb: u32, inter: bool) -> u32 {
        let mb = mb.max(1);
        if inter {
            mb.min(self.lim.total)
        } else {
            mb.min(self.lim.bg_cap())
        }
    }

    fn try_take(&self, s: &mut State, n: u32, inter: bool) -> bool {
        let ok = if inter {
            s.used + n <= self.lim.total
        } else {
            s.inter_wait == 0 && s.bg_used + n <= self.lim.bg_cap() && s.used + n <= self.lim.total
        };
        if ok {
            s.used += n;
            s.running += 1;
            if inter {
                s.inter_used += n;
            } else {
                s.bg_used += n;
            }
        }
        ok
    }

    pub async fn acquire(&self, mb: u32, inter: bool) -> Result<MemGuard<'_>, TooLarge> {
        if mb > self.lim.max_single {
            return Err(TooLarge { mb, max: self.lim.max_single });
        }
        let n = self.charge(mb, inter);
        let t0 = std::time::Instant::now();
        let mut _w = None;
        let mut _q = None;
        if inter {
            self.st.lock().unwrap_or_else(|e| e.into_inner()).inter_wait += 1;
            _w = Some(InterWait(self));
        } else {
            _q = Some(self.bg_queue.lock().await);
        }
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut s = self.st.lock().unwrap_or_else(|e| e.into_inner());
                let alone = s.running == 0;
                if self.try_take(&mut s, n, inter) {
                    drop(s);
                    if inter {
                        record_inter(n, self.lim.reserve, t0.elapsed());
                    }
                    // 기다림 표시(_w)와 배경 줄(_q)은 여기서 풀린다
                    return Ok(MemGuard { b: self, charged: n, inter, estimate: mb, alone });
                }
            }
            notified.await;
        }
    }
}

/// 화면 작업 통계 (진단용). 실제 사진에서 화면 요청이 예약(DERIVE_RESERVE_MB)을 넘는 비율과 기다린 시간을 본다.
#[derive(Clone, Copy, Default, Debug, serde::Serialize)]
pub struct InterStats {
    /// 화면 작업 수
    pub n: u64,
    /// 잡은 양이 예약보다 컸던 수 (배경이 돌고 있으면 기다릴 수 있다)
    pub over_reserve: u64,
    /// 기다린 시간 구간별 수: 0.05초 미만, 0.5초 미만, 2초 미만, 10초 미만, 그 이상
    pub wait_hist: [u64; 5],
    /// 예약을 넘은 작업만의 기다린 시간 구간별 수
    pub over_wait_hist: [u64; 5],
    pub wait_max_ms: u64,
    pub mb_max: u32,
}

pub static INTER_STATS: Mutex<InterStats> = Mutex::new(InterStats { n: 0, over_reserve: 0, wait_hist: [0; 5], over_wait_hist: [0; 5], wait_max_ms: 0, mb_max: 0 });

fn record_inter(mb: u32, reserve: u32, waited: std::time::Duration) {
    let ms = waited.as_millis() as u64;
    let b = match ms {
        0..50 => 0,
        50..500 => 1,
        500..2000 => 2,
        2000..10000 => 3,
        _ => 4,
    };
    let mut s = INTER_STATS.lock().unwrap_or_else(|e| e.into_inner());
    s.n += 1;
    s.wait_hist[b] += 1;
    if mb > reserve {
        s.over_reserve += 1;
        s.over_wait_hist[b] += 1;
    }
    s.wait_max_ms = s.wait_max_ms.max(ms);
    s.mb_max = s.mb_max.max(mb);
    if ms >= 500 {
        tracing::info!("interactive decode waited {ms}ms for {mb}MB (reserve {reserve}MB)");
    }
}

static GLOBAL: LazyLock<Budget> = LazyLock::new(|| Budget::new(Limits::from_env()));

thread_local! {
    static INTERACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// 지금 이 스레드가 처리하는 작업이 화면이 기다리는 작업인지 (작업마다 worker_loop 이 정한다)
pub fn set_interactive(on: bool) {
    INTERACTIVE.with(|c| c.set(on));
}

pub fn is_interactive() -> bool {
    INTERACTIVE.with(|c| c.get())
}

/// 디코딩에 쓸 메모리를 빌린다. 돌려받는 값을 들고 있는 동안 유지된다.
pub async fn mem(mb: u32) -> Result<MemGuard<'static>, TooLarge> {
    GLOBAL.acquire(mb, is_interactive()).await
}

pub fn limits() -> Limits {
    GLOBAL.lim
}

/// ffmpeg 한 번(동영상 프레임 한 장, 그리드 클립)이 쓰는 메모리 어림 (MB). 0.57.2 측정(4코어, ffmpeg 6.1, 스레드 기본값):
/// 4K HEVC 8비트 프레임 412MB·클립 336MB, 4K HEVC 10비트 프레임 514MB·클립 453MB. 화소 100만 개당 약 50MB + 60MB 로 잡는다.
/// 크기를 모르면 4K 로 본다. 0.57.1 까지는 크기와 상관없이 64MB 로 잡아서, 4K 영상과 큰 사진이 겹치면 실제로는 예산을 크게 넘었다.
pub fn video_mb(w: Option<i64>, h: Option<i64>) -> u32 {
    let (w, h) = match (w, h) {
        (Some(w), Some(h)) if w > 0 && h > 0 => (w as f64, h as f64),
        _ => (3840.0, 2160.0),
    };
    (60.0 + w * h / 1e6 * 50.0).clamp(100.0, 4000.0) as u32
}

/// 라이브/모션 포토 안의 짧은 영상: 사진 크기와 달리 보통 1080p~1440p 이다
pub const MOTION_CLIP_MB: u32 = 200;

/// 파일 머리를 못 읽었을 때 빌릴 양 (24MP 를 픽셀당 8바이트로)
pub const UNKNOWN_MB: u32 = 192;

/// DERIVE_MEM_TRACE 로그에 남길 값
pub struct MemPlanLog {
    pub fmt: &'static str,
    pub w: u32,
    pub h: u32,
    pub est: u32,
    pub charged: u32,
    pub alone: bool,
    pub inter: bool,
}

pub fn trace_enabled() -> bool {
    static T: LazyLock<bool> = LazyLock::new(|| std::env::var("DERIVE_MEM_TRACE").map(|v| v == "1").unwrap_or(false));
    *T
}

// ---------------------------------------------------------------- 실제 사용량 재기 (DERIVE_MEM_TRACE)

fn status_kb(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(0)
}

/// 최고 사용량(VmHWM)을 지금 값으로 되돌리고 지금 RSS(KB)를 돌려준다
pub fn trace_start() -> u64 {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    status_kb("VmRSS:")
}

/// 시작 뒤 최고 사용량에서 시작 때 RSS 를 뺀 값 (MB)
pub fn trace_peak_mb(start_kb: u64) -> f64 {
    status_kb("VmHWM:").saturating_sub(start_kb) as f64 / 1024.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    fn b(total: u32, reserve: u32, max_single: u32) -> Arc<Budget> {
        Arc::new(Budget::new(Limits { total, reserve, max_single }))
    }

    async fn soon<F: std::future::Future>(f: F) -> Option<F::Output> {
        tokio::time::timeout(Duration::from_millis(200), f).await.ok()
    }

    /// 배경 작업이 배경 몫을 다 쓰고, 큰 배경 작업이 줄 서 있어도 화면 작업은 곧바로 들어간다 (줄 앞 막힘 없음)
    #[tokio::test]
    async fn interactive_not_blocked_by_background_queue() {
        let bud = b(400, 100, 800);
        let g1 = bud.acquire(150, false).await.unwrap();
        let g2 = bud.acquire(150, false).await.unwrap();
        assert_eq!(bud.state().bg_used, 300);
        let b2 = bud.clone();
        let waiter = tokio::spawn(async move { b2.acquire(250, false).await.map(|_| ()) });
        tokio::time::sleep(Duration::from_millis(20)).await;
        let i = soon(bud.acquire(90, true)).await.expect("interactive must not wait").unwrap();
        assert_eq!(bud.state().inter_used, 90);
        drop(i);
        drop(g1);
        drop(g2);
        assert!(soon(waiter).await.is_some(), "background resumes after release");
    }

    /// 배경 작업은 화면 몫을 쓰지 않는다
    #[tokio::test]
    async fn background_never_takes_reserve() {
        let bud = b(400, 100, 800);
        let _a = bud.acquire(300, false).await.unwrap();
        assert!(soon(bud.acquire(1, false)).await.is_none(), "bg over its cap must wait");
        let _i = soon(bud.acquire(100, true)).await.expect("reserve free").unwrap();
    }

    /// 화면 작업이 기다리는 동안 새 배경 작업은 들어오지 않는다 (화면 작업이 굶지 않게)
    #[tokio::test]
    async fn waiting_interactive_blocks_new_background() {
        let bud = b(400, 100, 800);
        let big_inter = bud.acquire(350, true).await.unwrap();
        let b2 = bud.clone();
        let w = tokio::spawn(async move { b2.acquire(200, true).await.map(|_| ()) });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(bud.state().inter_wait, 1);
        assert!(soon(bud.acquire(10, false)).await.is_none(), "bg must wait while interactive waits");
        drop(big_inter);
        assert!(soon(w).await.is_some());
    }

    /// 화면 작업이 끝나면 배경 처리량이 돌아온다 (배경 몫 전체를 다시 쓸 수 있다)
    #[tokio::test]
    async fn background_recovers_after_interactive() {
        let bud = b(400, 100, 800);
        let i = bud.acquire(400, true).await.unwrap();
        let b2 = bud.clone();
        let w = tokio::spawn(async move {
            let a = b2.acquire(150, false).await.unwrap();
            let c = b2.acquire(150, false).await.unwrap();
            (a.charged(), c.charged())
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(bud.state().bg_used, 0);
        drop(i);
        assert_eq!(soon(w).await.unwrap().unwrap(), (150, 150));
    }

    /// 예산보다 큰 사진: 최대치 이하면 혼자 돌고, 넘으면 거절
    #[tokio::test]
    async fn oversized_policy() {
        let bud = b(400, 100, 640);
        assert_eq!(bud.acquire(700, false).await.err(), Some(TooLarge { mb: 700, max: 640 }));
        let g = bud.acquire(600, false).await.unwrap();
        assert_eq!(g.charged(), 300, "bg big image takes the whole bg share");
        assert!(soon(bud.acquire(10, false)).await.is_none(), "runs alone among bg");
        let i = soon(bud.acquire(50, true)).await.expect("reserve still free").unwrap();
        drop(i);
        drop(g);
        let gi = bud.acquire(600, true).await.unwrap();
        assert_eq!(gi.charged(), 400, "interactive big image takes the whole budget");
    }

    /// 기다리던 future 를 버려도(취소) 기다림 표시·몫이 새지 않는다. panic 이 나도 몫이 돌아온다
    #[tokio::test]
    async fn no_leak_on_cancel_or_panic() {
        let bud = b(400, 100, 800);
        let full = bud.acquire(400, true).await.unwrap();
        assert!(soon(bud.acquire(50, true)).await.is_none());
        assert!(soon(bud.acquire(50, false)).await.is_none());
        let s = bud.state();
        assert_eq!((s.inter_wait, s.running, s.used), (0, 1, 400));
        drop(full);
        let b2 = bud.clone();
        let r = tokio::spawn(async move {
            let _g = b2.acquire(200, false).await.unwrap();
            panic!("boom");
        })
        .await;
        assert!(r.is_err());
        let s = bud.state();
        assert_eq!((s.used, s.bg_used, s.inter_used, s.running, s.inter_wait), (0, 0, 0, 0, 0));
        // 줄도 막히지 않았다
        assert!(soon(bud.acquire(100, false)).await.is_some());
    }

    /// 여러 스레드(각자 런타임)에서 마구 빌려도 동시에 빌린 합이 예산을 넘지 않고, 끝나면 모두 돌아온다
    #[test]
    fn never_over_total_across_runtimes() {
        let bud = b(384, 96, 640);
        let peak = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let hs: Vec<_> = (0..5)
            .map(|t| {
                let (bud, peak) = (bud.clone(), peak.clone());
                std::thread::spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                    rt.block_on(async {
                        for k in 0..60u32 {
                            let mb = [20, 70, 150, 300, 500][((t * 7 + k * 3) % 5) as usize];
                            let g = bud.acquire(mb, t >= 3).await.unwrap();
                            peak.fetch_max(bud.state().used, std::sync::atomic::Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(1)).await;
                            drop(g);
                        }
                    });
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        assert!(peak.load(std::sync::atomic::Ordering::SeqCst) <= 384);
        let s = bud.state();
        assert_eq!((s.used, s.running, s.inter_wait), (0, 0, 0));
    }
}
