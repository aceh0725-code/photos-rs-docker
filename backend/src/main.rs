//! 사진 앱 백엔드 (Rust). 하나의 실행 파일이 하위 명령으로 api / worker / media / migrate / healthcheck 를 한다.
//!
//!   photos api        — 웹 API + 화면 파일 (포트 8080)
//!   photos worker     — 색인·썸네일·동영상 작업, 폴더 감시, 주기 작업 + media 서버(포트 8081)
//!   photos media      — media 서버만 따로 (선택)
//!   photos migrate    — DB 마이그레이션만 적용
//!   photos healthcheck <url> — 컨테이너 상태 확인 (200 이면 0)
//!   photos diag      — 사진이 안 보일 때 원인 진단 (읽기만 함)
//!   photos version   — 버전 출력

/// 정규식을 한 번만 컴파일해 두는 도구
macro_rules! re {
    ($s:expr) => {{
        static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        R.get_or_init(|| regex::Regex::new($s).unwrap())
    }};
}

mod api;
mod auth;
mod authz;
mod config;
mod db;
mod derivatives;
mod devnames;
mod diag;
mod dsm;
mod envdata;
mod filters;
mod heif;
mod imaging;
mod jobs;
mod livemotion;
mod motionkey;
mod localauth;
mod media_server;
mod proc;
mod records_state;
mod req;
mod sessions;
mod stream;
mod util;
mod watcher;
mod web;
mod zipstream;
mod worker;

use std::sync::Arc;

fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("LOG_LEVEL").unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).with_target(false).init();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    if cmd == "version" || cmd == "--version" {
        println!("photos {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if cmd == "healthcheck" {
        let url = args.get(2).cloned().unwrap_or_else(|| "http://127.0.0.1:8080/healthz".into());
        std::process::exit(healthcheck(&url));
    }
    init_logging();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    let arg2 = args.get(2).cloned();
    let r = rt.block_on(async {
        match cmd {
            "api" => run_api().await,
            "worker" => worker::main().await,
            "media" => {
                let settings = Arc::new(config::load_settings()?);
                let addr = std::env::var("MEDIA_BIND").unwrap_or_else(|_| "0.0.0.0:8081".into());
                media_server::run_standalone(settings, &addr).await
            }
            "diag" => diag::run().await,
            "passwd" => localauth::cli_passwd(arg2.as_deref()).await,
            "migrate" => {
                let settings = config::load_settings()?;
                let applied = db::ensure_schema(&settings.database_url).await?;
                println!("applied: {}", if applied.is_empty() { "none".to_string() } else { applied.join(", ") });
                Ok(())
            }
            _ => {
                eprintln!("usage: photos api|worker|media|migrate|diag|passwd <account>|healthcheck [url]|version");
                std::process::exit(2);
            }
        }
    });
    if let Err(e) = r {
        tracing::error!("fatal: {e:#}");
        std::process::exit(1);
    }
}

async fn run_api() -> anyhow::Result<()> {
    // 세션 비밀값 파일은 worker 가 처음 실행할 때 만든다. 아직 없으면 잠시 기다린다 (compose 가 다시 시작해 준다).
    let mut settings = config::load_settings()?;
    for _ in 0..30 {
        if settings.session_secret.len() >= config::MIN_SECRET_LENGTH {
            break;
        }
        tracing::warn!("session secret not ready yet; waiting for the worker to create it");
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        settings = config::load_settings()?;
    }
    db::ensure_schema(&settings.database_url).await?;
    // ffmpeg 잠금 자가 점검: worker 가 잠금 파일을 만들 시간을 두고 한 번 로그에 남긴다 (진단 화면은 열 때마다 다시 잰다)
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        let _ = tokio::task::spawn_blocking(|| crate::proc::log_lock_selftest("api")).await;
    });
    let addr = std::env::var("API_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    api::serve(Arc::new(settings), &addr).await
}

/// 아주 작은 HTTP GET (컨테이너 상태 확인용: 이미지에 curl/python 을 넣지 않는다)
fn healthcheck(url: &str) -> i32 {
    use std::io::{Read, Write};
    let rest = url.strip_prefix("http://").unwrap_or(url);
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let Ok(mut s) = std::net::TcpStream::connect(hostport) else { return 1 };
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(3)));
    if s.write_all(format!("GET {path} HTTP/1.0\r\nHost: {hostport}\r\nConnection: close\r\n\r\n").as_bytes()).is_err() {
        return 1;
    }
    let mut buf = [0u8; 64];
    let n = s.read(&mut buf).unwrap_or(0);
    let head = String::from_utf8_lossy(&buf[..n]);
    if head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200") {
        0
    } else {
        1
    }
}
