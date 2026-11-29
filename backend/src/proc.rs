//! 외부 프로그램(ffmpeg, ffprobe) 실행: 출력 수집 + 시간 제한 (파이썬 subprocess.run(capture_output, timeout) 과 같은 동작).
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Output {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug)]
pub enum ProcError {
    Spawn(std::io::Error),
    Timeout,
    /// ffmpeg 자리를 기다리다 시간이 다 됐다 (ffmpeg 는 돌지 않았다). 파일이 잘못된 것이 아니므로 실패로 기록하지 않는다.
    Busy,
}

impl std::fmt::Display for ProcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProcError::Spawn(e) if e.kind() == std::io::ErrorKind::NotFound => write!(f, "FileNotFoundError"),
            ProcError::Spawn(e) => write!(f, "OSError({e})"),
            ProcError::Timeout => write!(f, "TimeoutExpired"),
            ProcError::Busy => write!(f, "TimeoutExpired(ffmpeg busy)"),
        }
    }
}

pub fn run(mut cmd: Command, timeout: Duration) -> Result<Output, ProcError> {
    run_with_input(&mut cmd, None, timeout)
}

pub fn run_with_input(cmd: &mut Command, input: Option<Vec<u8>>, timeout: Duration) -> Result<Output, ProcError> {
    // ffmpeg 는 api·worker 를 통틀어 FFMPEG_PARALLEL 개까지만 (아래 ffmpeg_slot). 자리는 프로세스가 끝날 때까지 들고 있는다.
    // 실행 제한 시간은 자리를 얻은 뒤부터 센다. 0.57.1 은 자리를 기다리는 것도 같은 제한 시간까지만 하고 '시간 초과'로 돌려줘서,
    // 앞 ffmpeg 들이 길면 클립이 실패 표시로 남았다(다시 만들지 않음). 이제 worker 는 자리가 날 때까지 기다리고(작업이 취소되지 않는다),
    // api 는 요청 제한 시간만큼만 기다리며 못 얻으면 Busy(ffmpeg 는 돌지 않음)를 돌려준다.
    let _slot = if is_ffmpeg(cmd) {
        let wait = if slot_wait_unbounded() { None } else { Some(Instant::now() + timeout) };
        Some(ffmpeg_slot_wait(wait)?)
    } else {
        None
    };
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn().map_err(ProcError::Spawn)?;
    if let Some(data) = input {
        let mut stdin = child.stdin.take().unwrap();
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = stdin.write_all(&data);
        });
    }
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let t1 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let t2 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = t1.join();
                    let _ = t2.join();
                    return Err(ProcError::Timeout);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(ProcError::Spawn(e)),
        }
    };
    let stdout = t1.join().unwrap_or_default();
    let stderr = t2.join().unwrap_or_default();
    // 신호로 죽었으면 음수 신호 번호 (-9 = SIGKILL, 컨테이너 메모리 한도에 걸린 경우가 많다)
    use std::os::unix::process::ExitStatusExt;
    Ok(Output { code: status.code().unwrap_or_else(|| -status.signal().unwrap_or(1)), stdout, stderr })
}

// ---------------------------------------------------------------- ffmpeg 동시 실행 한도

/// 실행할 프로그램이 ffmpeg 인지 (`nice -n 15 ffmpeg ...` 처럼 앞에 붙은 것도). ffprobe 는 가벼워 세지 않는다.
pub fn is_ffmpeg(cmd: &Command) -> bool {
    use std::path::Path;
    let name = |s: &std::ffi::OsStr| Path::new(s).file_name().map(|n| n.to_os_string());
    let prog = name(cmd.get_program());
    if prog.as_deref() == Some(std::ffi::OsStr::new("ffmpeg")) {
        return true;
    }
    let wrapper = matches!(prog.as_deref().and_then(|p| p.to_str()), Some("nice" | "ionice" | "timeout" | "chrt" | "taskset"));
    wrapper && cmd.get_args().any(|a| name(a).as_deref() == Some(std::ffi::OsStr::new("ffmpeg")))
}

pub fn ffmpeg_parallel() -> usize {
    std::env::var("FFMPEG_PARALLEL").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1usize).clamp(1, 16)
}

/// 화면 요청용으로 따로 남겨 두는 ffmpeg 자리 수 (FFMPEG_INTERACTIVE_RESERVE, 기본 1, 0 이면 없음).
/// 배경 ffmpeg(클립·동영상 썸네일)는 FFMPEG_PARALLEL 자리만 쓰고, 화면 요청(라이브 포토 변환, 화면이 기다리는 동영상 썸네일)은
/// 그 자리가 다 차 있으면 이 자리를 쓴다. 그래서 배경 클립 인코딩이 길어도 화면 요청이 그 뒤에 줄 서지 않는다.
/// 동시에 도는 ffmpeg 는 많아야 PARALLEL + RESERVE 이고, 화면 요청이 없을 때는 PARALLEL 을 넘지 않는다.
pub fn ffmpeg_reserve() -> usize {
    std::env::var("FFMPEG_INTERACTIVE_RESERVE").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1usize).min(4)
}

/// 잠금 파일을 못 쓰면 ffmpeg 를 돌리지 않는다 (FFMPEG_LOCK_STRICT=1). 기본은 이 프로세스 안에서만 세고 경고·진단에 남긴다.
fn lock_strict() -> bool {
    matches!(std::env::var("FFMPEG_LOCK_STRICT").ok().as_deref().map(str::trim), Some("1" | "true" | "yes" | "on"))
}

/// 잠금 파일을 두는 폴더. api 와 worker 가 같이 연결하는 파생 폴더 안이라 두 컨테이너가 같은 자리를 나눠 쓴다.
fn lock_dir() -> Option<std::path::PathBuf> {
    if let Ok(d) = std::env::var("FFMPEG_LOCK_DIR") {
        return Some(d.into());
    }
    std::env::var("DERIVATIVE_ROOT").ok().map(|r| std::path::Path::new(&r).join(".locks"))
}

pub fn lock_dir_display() -> String {
    lock_dir().map(|d| d.display().to_string()).unwrap_or_else(|| "(없음)".into())
}

thread_local! {
    static FF_INTERACTIVE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// 이 스레드에서 부르는 ffmpeg 가 화면 요청인지 정해 두고 f 를 부른다 (worker 의 화면 작업용). 정하지 않으면 api 는 화면, worker 는 배경.
pub fn with_ffmpeg_interactive<T>(on: bool, f: impl FnOnce() -> T) -> T {
    let prev = FF_INTERACTIVE.with(|c| c.replace(Some(on)));
    struct Back(Option<bool>);
    impl Drop for Back {
        fn drop(&mut self) {
            FF_INTERACTIVE.with(|c| c.set(self.0));
        }
    }
    let _b = Back(prev);
    f()
}

fn ffmpeg_interactive_now() -> bool {
    FF_INTERACTIVE.with(|c| c.get()).unwrap_or(!slot_wait_unbounded())
}

/// 잡고 있는 동안 ffmpeg 한 자리. 놓을 때(drop, panic 으로 풀릴 때 포함) 자리가 돌아간다.
/// 파일 잠금(flock)은 프로세스가 죽어도 커널이 풀어 준다.
pub struct FfmpegSlot {
    _file: Option<std::fs::File>,
    _local: Option<LocalSlot>,
    pub reserved: bool,
}

/// 잠금 파일을 쓸 수 없을 때(폴더 권한 등) 이 프로세스 안에서만 세는 자리
pub struct LocalSlot;
static LOCAL: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
static LOCAL_CV: std::sync::Condvar = std::sync::Condvar::new();
impl Drop for LocalSlot {
    fn drop(&mut self) {
        let mut n = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
        *n = n.saturating_sub(1);
        LOCAL_CV.notify_all();
    }
}

fn open_named(dir: &std::path::Path, name: &str) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let p = dir.join(name);
    let _ = std::fs::create_dir_all(dir);
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o666)
        .open(&p)
        .or_else(|_| std::fs::File::open(&p)) // api 는 다른 uid 라 worker 가 만든 파일을 읽기로만 열 수 있다 (flock 은 읽기로 열어도 된다)
        .ok()
}

fn open_lock(dir: &std::path::Path, i: usize) -> Option<std::fs::File> {
    open_named(dir, &format!("ffmpeg-{i}.lock"))
}

fn lock_names() -> Vec<String> {
    let mut v: Vec<String> = (0..ffmpeg_parallel()).map(|i| format!("ffmpeg-{i}.lock")).collect();
    v.extend((0..ffmpeg_reserve()).map(|i| format!("ffmpeg-r{i}.lock")));
    v.push("ffmpeg-wait.lock".into());
    v.push("selftest.lock".into());
    v
}

/// 잠금 파일을 만들어 둔다 (worker 시작 때). api 는 다른 uid 라 만들 수 없으므로 worker 가 먼저 만들어 모두가 열 수 있게 한다.
pub fn prepare_ffmpeg_locks() {
    if let Some(dir) = lock_dir() {
        for n in lock_names() {
            if open_named(&dir, &n).is_none() {
                tracing::warn!("cannot create ffmpeg lock file {n} in {}", dir.display());
                return;
            }
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir.join(&n), std::fs::Permissions::from_mode(0o666));
        }
    }
}

fn flock_nb(f: &std::fs::File, op: libc::c_int) -> bool {
    use std::os::unix::io::AsRawFd;
    unsafe { libc::flock(f.as_raw_fd(), op | libc::LOCK_NB) == 0 }
}

/// 잠금 자가 점검: 폴더, 파일 시스템 종류, 같은 파일을 따로 두 번 열어 한쪽이 잠그면 다른 쪽이 못 잠그는지(flock 이 이 볼륨에서 실제로 막는지).
/// 결과 한 줄을 돌려준다. 시작할 때 로그에 남기고 진단에 보인다.
pub fn lock_selftest() -> (bool, String) {
    let Some(dir) = lock_dir() else { return (false, "잠금 폴더 없음 (DERIVATIVE_ROOT 미설정)".into()) };
    let fs = {
        let c = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).unwrap_or_default();
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut st) } == 0 {
            match st.f_type as i64 {
                0x9123683E => "btrfs".to_string(),
                0xEF53 => "ext4".to_string(),
                0x794c7630 => "overlayfs".to_string(),
                0x01021994 => "tmpfs".to_string(),
                0x6969 => "nfs".to_string(),
                0xFF534D42 | 0xFE534D42 => "cifs/smb".to_string(),
                t => format!("0x{t:x}"),
            }
        } else {
            "알 수 없음".to_string()
        }
    };
    let names = lock_names();
    let missing: Vec<&String> = names.iter().filter(|n| open_named(&dir, n).is_none()).collect();
    if !missing.is_empty() {
        return (false, format!("잠금 파일을 열 수 없음: {} (폴더 {} · {fs})", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "), dir.display()));
    }
    let (Some(a), Some(b)) = (open_named(&dir, "selftest.lock"), open_named(&dir, "selftest.lock")) else {
        return (false, format!("selftest.lock 을 열 수 없음 ({fs})"));
    };
    // 다른 프로세스가 마침 점검 중이면 잠시 기다린다
    let mut got = false;
    for _ in 0..40 {
        if flock_nb(&a, libc::LOCK_EX) {
            got = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    if !got {
        return (false, format!("selftest.lock 을 잠글 수 없음 ({fs}, {})", dir.display()));
    }
    let blocked = !flock_nb(&b, libc::LOCK_EX);
    flock_nb(&a, libc::LOCK_UN);
    let after = flock_nb(&b, libc::LOCK_EX);
    flock_nb(&b, libc::LOCK_UN);
    if blocked && after {
        (true, format!("정상: {} ({fs}) 에서 flock 이 막고 풀림, 자리 {} + 화면 예약 {}", dir.display(), ffmpeg_parallel(), ffmpeg_reserve()))
    } else {
        (false, format!("flock 이 이 볼륨에서 막지 않음 ({fs}, 막힘={blocked}, 풀림={after}): 컨테이너 사이 ffmpeg 한도가 지켜지지 않는다"))
    }
}

static SELFTEST: std::sync::OnceLock<(bool, String)> = std::sync::OnceLock::new();

/// 시작할 때 한 번 점검하고 로그에 남긴다. 결과는 진단에서 다시 읽는다.
pub fn log_lock_selftest(who: &str) -> (bool, String) {
    let r = SELFTEST.get_or_init(lock_selftest).clone();
    if r.0 {
        tracing::info!("ffmpeg lock selftest ({who}): {}", r.1);
    } else {
        tracing::warn!("ffmpeg lock selftest ({who}) FAILED: {} · strict={}", r.1, lock_strict());
    }
    r
}

pub fn lock_selftest_cached() -> (bool, String) {
    SELFTEST.get_or_init(lock_selftest).clone()
}

static SLOT_WAIT_UNBOUNDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// worker 가 시작할 때 부른다: ffmpeg 자리를 시간 제한 없이 기다린다 (자리를 쥔 ffmpeg 는 자기 제한 시간에 끝나므로 언젠가 난다).
pub fn set_slot_wait_unbounded() {
    SLOT_WAIT_UNBOUNDED.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn slot_wait_unbounded() -> bool {
    SLOT_WAIT_UNBOUNDED.load(std::sync::atomic::Ordering::Relaxed)
}

/// 기다린 시간 통계 (진단용): [화면, 배경] 별 횟수·1초 넘게 기다린 횟수·가장 긴 기다림(ms)·예약 자리 쓴 횟수
pub static FF_STATS: std::sync::Mutex<[[u64; 4]; 2]> = std::sync::Mutex::new([[0; 4]; 2]);

fn ffmpeg_slot_wait(deadline: Option<Instant>) -> Result<FfmpegSlot, ProcError> {
    let inter = ffmpeg_interactive_now();
    let t0 = Instant::now();
    let r = ffmpeg_slot_prio(deadline.unwrap_or_else(|| t0 + Duration::from_secs(10 * 365 * 86400)), inter);
    let waited = t0.elapsed();
    {
        let mut s = FF_STATS.lock().unwrap_or_else(|e| e.into_inner());
        let k = &mut s[if inter { 0 } else { 1 }];
        k[0] += 1;
        if waited > Duration::from_secs(1) {
            k[1] += 1;
        }
        k[2] = k[2].max(waited.as_millis() as u64);
        if matches!(&r, Ok(sl) if sl.reserved) {
            k[3] += 1;
        }
    }
    if waited > Duration::from_secs(if inter { 2 } else { 30 }) {
        tracing::info!("ffmpeg slot waited {:.1}s interactive={inter}", waited.as_secs_f64());
    }
    r
}

/// 배경 ffmpeg 용 (예전 이름). 자리를 기다려 잡는다. deadline 까지 못 잡으면 Busy.
pub fn ffmpeg_slot(deadline: Instant) -> Result<FfmpegSlot, ProcError> {
    ffmpeg_slot_prio(deadline, false)
}

pub fn ffmpeg_slot_prio(deadline: Instant, inter: bool) -> Result<FfmpegSlot, ProcError> {
    let n = ffmpeg_parallel();
    let rsv = if inter { ffmpeg_reserve() } else { 0 };
    if let Some(dir) = lock_dir() {
        let files: Vec<std::fs::File> = (0..n).filter_map(|i| open_lock(&dir, i)).collect();
        let reserve: Vec<std::fs::File> = (0..rsv).filter_map(|i| open_named(&dir, &format!("ffmpeg-r{i}.lock"))).collect();
        let wait = open_named(&dir, "ffmpeg-wait.lock");
        if files.len() == n && reserve.len() == rsv {
            let take = |list: &[std::fs::File], reserved: bool| -> Option<FfmpegSlot> {
                for f in list {
                    if flock_nb(f, libc::LOCK_EX) {
                        if let Ok(k) = f.try_clone() {
                            // 같은 열린 파일을 가리키는 복제본: 나머지를 닫아도 잠금은 이 복제본이 닫힐 때 풀린다
                            return Some(FfmpegSlot { _file: Some(k), _local: None, reserved });
                        }
                        flock_nb(f, libc::LOCK_UN);
                    }
                }
                None
            };
            let mut marked = false;
            loop {
                if inter {
                    if let Some(s) = take(&files, false).or_else(|| take(&reserve, true)) {
                        return Ok(s);
                    }
                    // 화면 요청이 기다린다는 표시 (공유 잠금). 배경은 이 표시가 있으면 새 자리를 잡지 않는다
                    if !marked {
                        if let Some(w) = &wait {
                            marked = flock_nb(w, libc::LOCK_SH);
                        }
                    }
                } else {
                    let inter_waiting = match &wait {
                        Some(w) => {
                            if flock_nb(w, libc::LOCK_EX) {
                                flock_nb(w, libc::LOCK_UN);
                                false
                            } else {
                                true
                            }
                        }
                        None => false,
                    };
                    if !inter_waiting {
                        if let Some(s) = take(&files, false) {
                            return Ok(s);
                        }
                    }
                }
                if Instant::now() >= deadline {
                    return Err(ProcError::Busy);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        if lock_strict() {
            static WARN_S: std::sync::Once = std::sync::Once::new();
            WARN_S.call_once(|| tracing::error!("ffmpeg lock files unavailable in {}; FFMPEG_LOCK_STRICT=1 so ffmpeg is not run", dir.display()));
            return Err(ProcError::Spawn(std::io::Error::other("ffmpeg lock unavailable (FFMPEG_LOCK_STRICT)")));
        }
        static WARN: std::sync::Once = std::sync::Once::new();
        WARN.call_once(|| tracing::warn!("ffmpeg lock files unavailable in {}; limiting ffmpeg within this process only", dir.display()));
    }
    let n = n + rsv;
    let mut cur = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    while *cur >= n {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ProcError::Busy);
        }
        cur = LOCAL_CV.wait_timeout(cur, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    *cur += 1;
    Ok(FfmpegSlot { _file: None, _local: Some(LocalSlot), reserved: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// 가짜 ffmpeg: 시작·끝 시각(ns)을 로그에 적고 잠깐 잔다
    fn fake(dir: &std::path::Path, sleep: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("ffmpeg");
        let mut f = std::fs::File::create(&p).unwrap();
        writeln!(f, "#!/bin/sh\necho \"s $(date +%s%N)\" >> \"$LOG\"\nsleep {sleep}\necho \"e $(date +%s%N)\" >> \"$LOG\"").unwrap();
        drop(f);
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// 로그에서 동시에 돌던 최대 개수
    fn max_overlap(log: &std::path::Path) -> (usize, usize) {
        let mut ev: Vec<(u128, i32)> = std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let (k, t) = l.split_once(' ')?;
                Some((t.trim().parse().ok()?, if k == "s" { 1 } else { -1 }))
            })
            .collect();
        ev.sort_by_key(|e| (e.0, e.1)); // 같은 시각이면 끝(-1)을 먼저
        let (mut cur, mut max, mut starts) = (0i32, 0i32, 0usize);
        for (_, d) in ev {
            cur += d;
            max = max.max(cur);
            if d > 0 {
                starts += 1;
            }
        }
        (max as usize, starts)
    }

    fn setup(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!("ffgate-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        (base.clone(), base.join("ffmpeg.log"))
    }

    #[test]
    fn detects_ffmpeg() {
        assert!(is_ffmpeg(&Command::new("ffmpeg")));
        assert!(is_ffmpeg(&Command::new("/usr/bin/ffmpeg")));
        let mut c = Command::new("nice");
        c.args(["-n", "15", "ffmpeg", "-i", "x"]);
        assert!(is_ffmpeg(&c));
        assert!(!is_ffmpeg(&Command::new("ffprobe")));
        let mut c = Command::new("nice");
        c.args(["-n", "15", "convert"]);
        assert!(!is_ffmpeg(&c));
    }

    /// 자식 프로세스로 돌 때: 가짜 ffmpeg 를 3번 동시에 (스레드 3개)
    #[test]
    fn child_burst() {
        let Ok(bin) = std::env::var("FFGATE_CHILD_BIN") else { return };
        let hs: Vec<_> = (0..3)
            .map(|_| {
                let b = bin.clone();
                std::thread::spawn(move || run(Command::new(&b), Duration::from_secs(30)).map(|o| o.code))
            })
            .collect();
        for h in hs {
            assert_eq!(h.join().unwrap().unwrap(), 0);
        }
    }

    /// FFMPEG_PARALLEL=1: 프로세스 3개 x 스레드 3개가 동시에 불러도 ffmpeg 는 한 번에 하나
    #[test]
    fn one_at_a_time_across_processes() {
        let (dir, log) = setup("x");
        let bin = fake(&dir, "0.15");
        let me = std::env::current_exe().unwrap();
        let kids: Vec<_> = (0..3)
            .map(|_| {
                std::process::Command::new(&me)
                    .args(["--exact", "proc::tests::child_burst", "--test-threads=1"])
                    .env("FFGATE_CHILD_BIN", &bin)
                    .env("FFMPEG_LOCK_DIR", dir.join("locks"))
                    .env("FFMPEG_PARALLEL", "1")
                    .env("FFMPEG_INTERACTIVE_RESERVE", "0")
                    .env("LOG", &log)
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut k in kids {
            assert!(k.wait().unwrap().success());
        }
        let (max, starts) = max_overlap(&log);
        assert_eq!(starts, 9, "ffmpeg runs");
        assert_eq!(max, 1, "ffmpeg ran {max} at once");
    }

    /// FFMPEG_PARALLEL=2 이면 둘까지 같이 돈다 (한도가 실제로 숫자대로인지)
    #[test]
    fn two_when_parallel_two() {
        let (dir, log) = setup("two");
        let bin = fake(&dir, "0.3");
        let me = std::env::current_exe().unwrap();
        let kids: Vec<_> = (0..2)
            .map(|_| {
                std::process::Command::new(&me)
                    .args(["--exact", "proc::tests::child_burst", "--test-threads=1"])
                    .env("FFGATE_CHILD_BIN", &bin)
                    .env("FFMPEG_LOCK_DIR", dir.join("locks"))
                    .env("FFMPEG_PARALLEL", "2")
                    .env("FFMPEG_INTERACTIVE_RESERVE", "0")
                    .env("LOG", &log)
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut k in kids {
            assert!(k.wait().unwrap().success());
        }
        let (max, starts) = max_overlap(&log);
        assert_eq!(starts, 6);
        assert_eq!(max, 2, "ffmpeg ran {max} at once");
    }

    /// 자리를 잡은 채 시간 초과·panic 이 나도 자리가 돌아온다
    #[test]
    fn slot_returned_after_timeout_and_panic() {
        let (dir, _log) = setup("rel");
        let locks = dir.join("locks");
        // 이 테스트는 잠금 함수를 직접 쓴다 (전역 환경변수를 건드리지 않게 같은 로직을 폴더만 바꿔 부른다)
        let grab = |deadline: Instant| -> Option<std::fs::File> {
            use std::os::unix::io::AsRawFd;
            let f = open_lock(&locks, 0)?;
            loop {
                if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                    return Some(f);
                }
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let a = grab(Instant::now()).expect("first");
        assert!(grab(Instant::now() + Duration::from_millis(100)).is_none(), "held slot must block");
        drop(a);
        assert!(grab(Instant::now()).is_some(), "released after drop");
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = grab(Instant::now()).unwrap();
            panic!("boom");
        }));
        assert!(r.is_err());
        assert!(grab(Instant::now()).is_some(), "released after panic");
    }

    /// 시간 초과로 죽인 ffmpeg 의 자리는 곧바로 다음 차례로 간다 (run 경로 전체)
    #[test]
    fn run_timeout_releases() {
        use std::os::unix::fs::PermissionsExt;
        let Ok(_) = std::env::var("FFGATE_RUN_TIMEOUT") else {
            // 전역 환경(FFMPEG_LOCK_DIR)을 이 테스트만의 값으로 쓰도록 자식 프로세스로 돌린다
            let (dir, log) = setup("to");
            let fast = fake(&dir, "0");
            let slow_dir = dir.join("slow");
            std::fs::create_dir_all(&slow_dir).unwrap();
            let slow = slow_dir.join("ffmpeg");
            std::fs::write(&slow, "#!/bin/sh\nexec sleep 5\n").unwrap();
            std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
            let me = std::env::current_exe().unwrap();
            let st = std::process::Command::new(&me)
                .args(["--exact", "proc::tests::run_timeout_releases", "--test-threads=1"])
                .env("FFGATE_RUN_TIMEOUT", "1")
                .env("FFGATE_FAST", &fast)
                .env("FFGATE_SLOW", &slow)
                .env("FFMPEG_LOCK_DIR", dir.join("locks"))
                .env("FFMPEG_PARALLEL", "1")
                .env("FFMPEG_INTERACTIVE_RESERVE", "0")
                .env("LOG", &log)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(st.success());
            return;
        };
        let t = Instant::now();
        assert!(matches!(run(Command::new(std::env::var("FFGATE_SLOW").unwrap()), Duration::from_millis(300)), Err(ProcError::Timeout)));
        assert!(t.elapsed() < Duration::from_secs(2));
        // 자리가 새면 이 호출은 자리를 못 잡고 시간 초과가 된다
        let o = run(Command::new(std::env::var("FFGATE_FAST").unwrap()), Duration::from_millis(500));
        assert!(matches!(o, Ok(ref o) if o.code == 0), "second ffmpeg did not get the slot");
    }

    /// 자리를 기다린 시간은 실행 제한 시간에 들지 않는다. api 는 제한 시간만큼만 기다리고(넘으면 Busy), worker 는 끝까지 기다린다
    #[test]
    fn wait_not_counted_in_timeout() {
        let Ok(_) = std::env::var("FFGATE_WAIT") else {
            let (dir, log) = setup("wait");
            let d3 = dir.join("d3");
            std::fs::create_dir_all(&d3).unwrap();
            let s3 = fake(&d3, "0.3");
            let d9 = dir.join("d9");
            std::fs::create_dir_all(&d9).unwrap();
            let s9 = fake(&d9, "0.9");
            let me = std::env::current_exe().unwrap();
            let st = std::process::Command::new(&me)
                .args(["--exact", "proc::tests::wait_not_counted_in_timeout", "--test-threads=1"])
                .env("FFGATE_WAIT", "1")
                .env("FFGATE_S3", &s3)
                .env("FFGATE_S9", &s9)
                .env("FFMPEG_LOCK_DIR", dir.join("locks"))
                .env("FFMPEG_PARALLEL", "1")
                .env("FFMPEG_INTERACTIVE_RESERVE", "0")
                .env("LOG", &log)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(st.success());
            return;
        };
        let s3 = std::env::var("FFGATE_S3").unwrap();
        let s9 = std::env::var("FFGATE_S9").unwrap();
        let hold = |bin: String| std::thread::spawn(move || run(Command::new(bin), Duration::from_secs(5)).map(|o| o.code));
        // 1) api: 앞 ffmpeg 0.3초 + 내 ffmpeg 0.3초, 제한 0.5초. 제한 시간은 자리를 얻은 뒤부터라 성공
        let a = hold(s3.clone());
        std::thread::sleep(Duration::from_millis(60));
        let r = run(Command::new(&s3), Duration::from_millis(500));
        assert!(matches!(r, Ok(ref o) if o.code == 0), "api: wait counted in timeout: {:?}", r.as_ref().err());
        assert_eq!(a.join().unwrap().unwrap(), 0);
        // 2) api: 앞 ffmpeg 0.9초, 제한 0.3초 → 자리를 못 얻어 Busy (0.57.1 은 Timeout 이라 클립이 실패로 남았다)
        let a = hold(s9.clone());
        std::thread::sleep(Duration::from_millis(60));
        assert!(matches!(run(Command::new(&s3), Duration::from_millis(300)), Err(ProcError::Busy)));
        assert_eq!(a.join().unwrap().unwrap(), 0);
        // 3) worker: 같은 조건이어도 자리가 날 때까지 기다렸다가 돈다 (0.57.1 은 여기서 Timeout)
        set_slot_wait_unbounded();
        let a = hold(s9);
        std::thread::sleep(Duration::from_millis(60));
        let r = run(Command::new(&s3), Duration::from_millis(500));
        assert!(matches!(r, Ok(ref o) if o.code == 0), "worker: should wait for the slot");
        assert_eq!(a.join().unwrap().unwrap(), 0);
    }

    /// 화면 예약 자리: 배경 ffmpeg 가 자리를 쥐고 있어도 화면 요청은 바로 돈다.
    /// 둘 다 차 있을 때 화면 요청이 기다리면, 먼저 기다리던 배경보다 화면 요청이 먼저 자리를 얻는다.
    #[test]
    fn interactive_reserve_and_priority() {
        let Ok(_) = std::env::var("FFGATE_PRIO") else {
            let (dir, log) = setup("prio");
            let mk = |n: &str, sl: &str| {
                let d = dir.join(n);
                std::fs::create_dir_all(&d).unwrap();
                fake(&d, sl)
            };
            let (s1, s9) = (mk("d1", "0.1"), mk("d9", "0.9"));
            let me = std::env::current_exe().unwrap();
            let st = std::process::Command::new(&me)
                .args(["--exact", "proc::tests::interactive_reserve_and_priority", "--test-threads=1"])
                .env("FFGATE_PRIO", "1")
                .env("FFGATE_S1", &s1)
                .env("FFGATE_S9", &s9)
                .env("FFGATE_DIR", &dir)
                .env("FFMPEG_LOCK_DIR", dir.join("locks"))
                .env("FFMPEG_PARALLEL", "1")
                .env("FFMPEG_INTERACTIVE_RESERVE", "1")
                .env("LOG", &log)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(st.success());
            return;
        };
        set_slot_wait_unbounded();
        let (s1, s9) = (std::env::var("FFGATE_S1").unwrap(), std::env::var("FFGATE_S9").unwrap());
        let dir = std::path::PathBuf::from(std::env::var("FFGATE_DIR").unwrap());
        let go = |bin: String, inter: bool, log: std::path::PathBuf| {
            std::thread::spawn(move || {
                let mut c = Command::new(bin);
                c.env("LOG", &log);
                with_ffmpeg_interactive(inter, || run(c, Duration::from_secs(5)).map(|o| o.code))
            })
        };
        let first = |p: &std::path::Path| -> u128 {
            std::fs::read_to_string(p).unwrap().lines().find_map(|l| l.strip_prefix("s ").and_then(|t| t.trim().parse().ok())).unwrap()
        };
        let now_ns = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        // 1) 배경이 0.9초 쥐고 있어도 화면 요청은 0.2초 안에 시작한다
        let a = go(s9.clone(), false, dir.join("a.log"));
        std::thread::sleep(Duration::from_millis(80));
        let t = now_ns();
        let i = go(s1.clone(), true, dir.join("i.log"));
        assert_eq!(i.join().unwrap().unwrap(), 0);
        assert!(first(&dir.join("i.log")) - t < 200_000_000, "interactive waited behind background");
        assert_eq!(a.join().unwrap().unwrap(), 0);
        // 2) 배경 A 가 일반 자리, 화면 I1 이 예약 자리를 쥔 상태에서 화면 I2 와 배경 C 가 기다리면 I2 가 먼저
        let a = go(s9.clone(), false, dir.join("a2.log"));
        std::thread::sleep(Duration::from_millis(50));
        let i1 = go(s9.clone(), true, dir.join("i1.log"));
        std::thread::sleep(Duration::from_millis(50));
        let c = go(s1.clone(), false, dir.join("c.log"));
        std::thread::sleep(Duration::from_millis(50));
        let i2 = go(s1.clone(), true, dir.join("i2.log"));
        for h in [a, i1, c, i2] {
            assert_eq!(h.join().unwrap().unwrap(), 0);
        }
        assert!(first(&dir.join("i2.log")) < first(&dir.join("c.log")), "background started before waiting interactive");
        // 3) 화면 요청이 없으면 배경은 일반 자리만 쓴다: 배경 둘은 겹치지 않는다
        let b1 = go(s1.clone(), false, dir.join("b1.log"));
        let b2 = go(s1.clone(), false, dir.join("b2.log"));
        assert_eq!(b1.join().unwrap().unwrap(), 0);
        assert_eq!(b2.join().unwrap().unwrap(), 0);
        let (x, y) = (first(&dir.join("b1.log")), first(&dir.join("b2.log")));
        assert!(x.abs_diff(y) >= 90_000_000, "two background ffmpeg overlapped");
    }
}
