//! worker 상태 파일 (파생 폴더/.locks/worker-status.json). api 의 진단 화면이 읽는다.
//! 작업을 처리할 때만 (최대 30초에 한 번) 쓴다: 쉬는 동안에는 디스크를 건드리지 않는다.
use std::sync::Mutex;
use std::time::{Duration, Instant};

static LAST: Mutex<Option<Instant>> = Mutex::new(None);

pub fn path(root: &str) -> std::path::PathBuf {
    std::path::Path::new(root).join(".locks").join("worker-status.json")
}

pub fn maybe_write(root: &str) {
    {
        let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if l.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return;
        }
        *l = Some(Instant::now());
    }
    write_now(root);
}

fn proc_kb(key: &str) -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    s.lines().find(|l| l.starts_with(key))?.split_whitespace().nth(1)?.parse().ok()
}

/// 이 컨테이너(cgroup)의 메모리: 지금, 가장 높았던 값, 한도, 한도에 걸린 횟수, OOM 으로 죽은 수 (cgroup v1·v2 둘 다)
pub fn cgroup_memory() -> serde_json::Value {
    let rd = |p: &str| std::fs::read_to_string(p).ok().map(|s| s.trim().to_string());
    let mb = |v: Option<String>| v.and_then(|s| s.parse::<u64>().ok()).map(|b| b / 1048576);
    if let Some(cur) = rd("/sys/fs/cgroup/memory.current") {
        let ev = rd("/sys/fs/cgroup/memory.events").unwrap_or_default();
        let get = |k: &str| ev.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok());
        return serde_json::json!({
            "cgroup": "v2", "now_mb": mb(Some(cur)), "peak_mb": mb(rd("/sys/fs/cgroup/memory.peak")),
            "limit": rd("/sys/fs/cgroup/memory.max"), "hit_limit": get("max "), "oom_kill": get("oom_kill "),
        });
    }
    let b = "/sys/fs/cgroup/memory/";
    if let Some(cur) = rd(&format!("{b}memory.usage_in_bytes")) {
        let oc = rd(&format!("{b}memory.oom_control")).unwrap_or_default();
        let oom = oc.lines().find(|l| l.starts_with("oom_kill ")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok());
        return serde_json::json!({
            "cgroup": "v1", "now_mb": mb(Some(cur)), "peak_mb": mb(rd(&format!("{b}memory.max_usage_in_bytes"))),
            "limit_mb": mb(rd(&format!("{b}memory.limit_in_bytes"))), "hit_limit": rd(&format!("{b}memory.failcnt")).and_then(|v| v.parse::<u64>().ok()),
            "oom_kill": oom, "swap_peak_mb": mb(rd(&format!("{b}memory.memsw.max_usage_in_bytes"))),
        });
    }
    serde_json::Value::Null
}

pub fn ffmpeg_stats() -> serde_json::Value {
    let s = *crate::proc::FF_STATS.lock().unwrap_or_else(|e| e.into_inner());
    let one = |k: [u64; 4]| serde_json::json!({"runs": k[0], "waited_over_1s": k[1], "wait_max_ms": k[2], "used_reserve": k[3]});
    serde_json::json!({"interactive": one(s[0]), "background": one(s[1])})
}

pub fn write_now(root: &str) {
    let lim = super::budget::limits();
    let st = *super::budget::INTER_STATS.lock().unwrap_or_else(|e| e.into_inner());
    let (ok, lock) = crate::proc::lock_selftest_cached();
    let v = serde_json::json!({
        "at": chrono::Utc::now().to_rfc3339(),
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "rss_mb": proc_kb("VmRSS:").map(|k| k / 1024),
        "hwm_mb": proc_kb("VmHWM:").map(|k| k / 1024),
        "cgroup": cgroup_memory(),
        "budget": {"total_mb": lim.total, "reserve_mb": lim.reserve, "max_single_mb": lim.max_single},
        "interactive_decode": st,
        "ffmpeg": ffmpeg_stats(),
        "ffmpeg_lock": {"ok": ok, "detail": lock},
    });
    let p = path(root);
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, v.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}
