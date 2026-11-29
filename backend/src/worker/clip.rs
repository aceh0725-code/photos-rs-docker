//! 그리드 미리 재생용 짧은 영상 (기본 켜짐. .env 의 GRID_CLIPS=0 으로 끈다). 동영상과 라이브/모션 포토 둘 다 만든다.
//!
//! 긴 변 720px 이하, 앞 4초, 소리 없음, 중간 화질 H.264(yuv420p). derivative_root/clip/ 아래에 둔다.
//! 낮은 우선순위(nice 15)로 제한 시간 안에 만들고, 못 만들면 .fail 표시를 남겨 다시 시도하지 않는다 (앱은 원본으로 재생).
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::config::Settings;
use crate::db::{Db, RowExt};
use crate::derivatives as dv;

pub const SPEC: dv::Spec = dv::Spec { type_: "clip", size: 720 };
const SECONDS: u32 = 4;
const EDGE: u32 = 720;
const CRF: u32 = 28;

pub fn key_for(source_key: &str, ino: Option<i64>, rel: &str, size: i64, mtime_ns: i64) -> String {
    dv::cache_key(source_key, ino, rel, size, mtime_ns, &SPEC)
}

pub fn path_for(root: &str, key: &str) -> Option<String> {
    if key.len() < 4 {
        return None;
    }
    let root_real = std::fs::canonicalize(root).unwrap_or_else(|_| PathBuf::from(root));
    let p = root_real.join("clip").join(&key[..2]).join(&key[2..4]).join(format!("{key}.mp4"));
    let real = match std::fs::canonicalize(&p) {
        Ok(r) => r,
        Err(_) => p.clone(),
    };
    if real.starts_with(&root_real) && real != root_real {
        Some(real.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn cmd(src: &Path, dst: &str) -> Command {
    let vf = format!("scale='if(gt(iw,ih),min({EDGE},iw),-2)':'if(gt(iw,ih),-2,min({EDGE},ih))',format=yuv420p");
    let mut c = Command::new("nice");
    c.args(["-n", "15", "ffmpeg", "-nostdin", "-v", "error", "-y", "-i"]);
    c.arg(src);
    c.args(["-t", &SECONDS.to_string(), "-an", "-vf", &vf, "-c:v", "libx264", "-preset", "veryfast", "-crf", &CRF.to_string(), "-movflags", "+faststart", "-f", "mp4", dst]);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

pub async fn make(conn: &Db, settings: &Settings, asset_id: &str) -> anyhow::Result<&'static str> {
    if !settings.grid_clips {
        return Ok("off");
    }
    let Ok(aid) = uuid::Uuid::parse_str(asset_id) else { return Ok("skipped") };
    let row = conn
        .q1(
            "SELECT source_key, relative_path, media_type, file_size, mtime_ns, file_ino, status, motion_status, motion_source, \
             motion_offset, motion_length, motion_asset_id FROM assets WHERE id = %s",
            crate::args![aid],
        )
        .await?;
    let Some(row) = row else { return Ok("skipped") };
    if row.s(6) != "active" {
        return Ok("skipped");
    }
    let (source_key, rel, kind) = (row.s(0), row.s(1), row.s(2));
    let (size, mtime_ns, ino) = (row.oi64(3).unwrap_or(0), row.oi64(4).unwrap_or(0), row.oi64(5));
    let (mstatus, msrc) = (row.os(7), row.os(8));
    let motion = kind == "image" && mstatus.as_deref() == Some("supported") && matches!(msrc.as_deref(), Some("embedded_range") | Some("sidecar_file"));
    if kind != "video" && !motion {
        return Ok("skipped");
    }
    let key = key_for(&source_key, ino, &rel, size, mtime_ns);
    let Some(out) = path_for(&settings.derivative_root, &key) else { return Ok("skipped") };
    if Path::new(&out).is_file() || Path::new(&format!("{out}.fail")).is_file() {
        return Ok("exists");
    }
    let Some(source) = settings.source(&source_key) else { return Err(super::bad("unknown source")) };
    let mut full = super::full_path(source, &rel)?;
    match std::fs::symlink_metadata(&full) {
        Ok(st) => {
            if (st.size() as i64, st.mtime() * 1_000_000_000 + st.mtime_nsec()) != (size, mtime_ns) {
                return Ok("stale");
            }
        }
        Err(_) => return Ok("missing"),
    }
    if let Some(dir) = Path::new(&out).parent() {
        std::fs::create_dir_all(dir)?;
    }
    let pid = std::process::id();
    let tmp = format!("{out}.{pid}.tmp");
    let mut seg: Option<String> = None;
    if motion && msrc.as_deref() == Some("embedded_range") {
        let (moff, mlen) = (row.oi64(9), row.oi64(10));
        let (Some(moff), Some(mlen)) = (moff, mlen) else { return Ok("skipped") };
        if !(moff >= 0 && mlen > 0 && moff + mlen <= size) {
            return Ok("skipped");
        }
        let s = format!("{out}.{pid}.seg");
        let r = (|| -> std::io::Result<()> {
            use std::io::{Read, Seek, SeekFrom, Write};
            let mut fi = std::fs::File::open(&full)?;
            fi.seek(SeekFrom::Start(moff as u64))?;
            let mut buf = vec![0u8; mlen as usize];
            fi.read_exact(&mut buf)?;
            std::fs::File::create(&s)?.write_all(&buf)
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&s);
            return Ok("missing");
        }
        full = PathBuf::from(&s);
        seg = Some(s);
    } else if motion {
        let pr = conn
            .q1(
                "SELECT source_key, relative_path, file_size, mtime_ns FROM assets WHERE id = %s AND status IN ('active', 'processing')",
                crate::args![row.ouuid(11)],
            )
            .await?;
        match pr {
            Some(pr) if pr.s(0) == source_key && pr.oi64(2).is_some() => full = super::full_path(source, &pr.s(1))?,
            _ => return Ok("skipped"),
        }
    }
    // 디코딩 예산에서 ffmpeg 몫을 빌린다 (배경 작업). 4K 영상 클립은 300~450MB 를 쓴다
    let est = if motion {
        super::budget::MOTION_CLIP_MB
    } else {
        let wh = conn.q1("SELECT width, height FROM assets WHERE id = %s", crate::args![aid]).await?;
        super::budget::video_mb(wh.as_ref().and_then(|r| r.oi64(0)), wh.as_ref().and_then(|r| r.oi64(1)))
    };
    let _mem = super::budget::mem(est.min(super::budget::limits().max_single)).await.ok();
    let timeout = Duration::from_secs_f64((settings.derive_timeout_seconds * 3.0).max(30.0));
    let c = cmd(&full, &tmp);
    // ffmpeg 동시 실행 한도(FFMPEG_PARALLEL, api·worker 공통)는 proc::run 이 ffmpeg 가 끝날 때까지 지킨다
    let r = tokio::task::spawn_blocking(move || crate::proc::run(c, timeout)).await;
    if let Some(s) = &seg {
        let _ = std::fs::remove_file(s);
    }
    if let Ok(Err(crate::proc::ProcError::Busy)) = &r {
        // ffmpeg 자리를 못 얻었을 뿐 파일 문제가 아니다: 실패 표시를 남기지 않는다 (그리드가 다시 요청하면 다시 만든다)
        let _ = std::fs::remove_file(&tmp);
        return Ok("busy");
    }
    let ok = matches!(&r, Ok(Ok(o)) if o.code == 0) && std::fs::rename(&tmp, &out).is_ok();
    if ok {
        return Ok("made");
    }
    // 실패 표시에 까닭을 적는다 (진단에서 읽는다): 종료 코드, 신호(9 는 보통 메모리 부족으로 죽은 것), 시간 초과, ffmpeg 오류 끝부분
    let why = match &r {
        Ok(Ok(o)) => {
            let s = String::from_utf8_lossy(&o.stderr);
            let tail: String = s.trim().chars().rev().take(240).collect::<Vec<_>>().into_iter().rev().collect();
            let code = if o.code < 0 { format!("signal={}", -o.code) } else { format!("exit={}", o.code) };
            // 진단에 보이므로 사진 경로는 지운다
            let tail = tail.replace(&*full.to_string_lossy(), "<원본>").replace(&tmp, "<임시>");
            format!("{code} {}", tail.replace('\n', " / "))
        }
        Ok(Err(e)) => e.to_string(),
        Err(e) => format!("join: {e}"),
    };
    tracing::warn!("grid clip failed asset={asset_id} why={why}");
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::write(format!("{out}.fail"), format!("{} {asset_id} {why}\n", chrono::Utc::now().to_rfc3339()));
    Ok("failed")
}
