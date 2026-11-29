//! 원본 파일의 바이트 구간을 HTTP Range 로 전달한다 (예전 app/api/stream.py, originals.py).
//! 원본을 읽기만 하고 (offset, length) 구간 밖은 절대 내보내지 않는다. 경로는 요청마다 소스 루트 아래인지 다시 확인한다.
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::HeaderMap;
use axum::response::Response;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::config::Settings;
use crate::db::RowExt;
use crate::web::ApiError;

pub const CHUNK: usize = 256 * 1024;
pub const VISIBLE_STATUSES: [&str; 2] = ["active", "processing"];
pub const SIGN_TTL: i64 = 30;
pub const KINDS: [&str; 4] = ["video", "motion", "original", "live"];

pub fn not_found(why: impl Into<String>) -> ApiError {
    ApiError::not_found().why(why)
}

pub enum RangeResult {
    None,
    Range(u64, u64),
    Unsatisfiable,
}

pub fn parse_range(header: Option<&str>, length: u64) -> RangeResult {
    let Some(h) = header else { return RangeResult::None };
    if length == 0 {
        return RangeResult::None;
    }
    let Some(c) = re!(r"^bytes=(\d*)-(\d*)$").captures(h.trim()) else { return RangeResult::None };
    let (a, b) = (c[1].to_string(), c[2].to_string());
    if a.is_empty() && b.is_empty() {
        return RangeResult::None;
    }
    if a.is_empty() {
        let n: u64 = b.parse().unwrap_or(u64::MAX);
        if n == 0 {
            return RangeResult::Unsatisfiable;
        }
        return RangeResult::Range(length.saturating_sub(n), length - 1);
    }
    let start: u64 = a.parse().unwrap_or(u64::MAX);
    let end: u64 = if b.is_empty() { length - 1 } else { b.parse().unwrap_or(u64::MAX) };
    if start >= length {
        return RangeResult::Unsatisfiable;
    }
    if end < start {
        return RangeResult::None;
    }
    RangeResult::Range(start, end.min(length - 1))
}

fn realpath(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// 소스 루트 안의 실제 경로. 루트 밖이면 404.
pub fn full_path(settings: &Settings, source_key: &str, rel: &str) -> Result<PathBuf, ApiError> {
    let source = settings.source(source_key);
    let parts: Vec<&str> = if rel.is_empty() { vec![] } else { rel.split('/').collect() };
    if source.is_none()
        || parts.is_empty()
        || rel.starts_with('/')
        || rel.contains('\0')
        || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(not_found("source_or_path"));
    }
    let root = realpath(Path::new(&source.unwrap().root));
    let mut parent = root.clone();
    for p in &parts[..parts.len() - 1] {
        parent.push(p);
    }
    let parent = realpath(&parent);
    if parent != root && !parent.starts_with(&root) {
        return Err(not_found("outside_root"));
    }
    Ok(parent.join(parts[parts.len() - 1]))
}

fn errno_name(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::ENOENT) => "ENOENT".into(),
        Some(libc::EACCES) => "EACCES".into(),
        Some(libc::ELOOP) => "ELOOP".into(),
        Some(libc::ENOTDIR) => "ENOTDIR".into(),
        Some(libc::EPERM) => "EPERM".into(),
        Some(libc::EIO) => "EIO".into(),
        _ => "?".into(),
    }
}

/// 파일을 열고 색인 때와 같은 파일인지 확인한다 (바뀌었거나 사라졌으면 404).
pub fn open_checked(path: &Path, size: i64, mtime_ns: i64, ino: Option<i64>) -> Result<std::fs::File, ApiError> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| not_found(format!("open:{}", errno_name(&e))))?;
    let st = f.metadata().map_err(|_| not_found("stat"))?;
    if !st.file_type().is_file() {
        return Err(not_found("not_regular"));
    }
    let mut changed = Vec::new();
    if st.size() as i64 != size {
        changed.push("size");
    }
    let m = st.mtime() * 1_000_000_000 + st.mtime_nsec();
    if m != mtime_ns {
        changed.push("mtime");
    }
    if let Some(i) = ino {
        if st.ino() as i64 != i {
            changed.push("inode");
        }
    }
    if !changed.is_empty() {
        return Err(not_found(format!("changed:{}", changed.join("+"))));
    }
    Ok(f)
}

fn body_stream(file: std::fs::File, pos: u64, n: u64) -> Body {
    let stream = async_stream(file, pos, n);
    Body::from_stream(stream)
}

fn async_stream(file: std::fs::File, pos: u64, n: u64) -> impl futures::Stream<Item = std::io::Result<bytes::Bytes>> {
    use bytes::BufMut;
    // 청크마다 0 으로 채운 새 Vec 을 만들지 않고, 한 BytesMut 의 빈 자리에 바로 읽는다.
    // 앞 청크가 다 전송돼 버려지면 같은 메모리를 다시 쓴다.
    futures::stream::unfold((Some(tokio::fs::File::from_std(file)), pos, n, false, bytes::BytesMut::new()), |(f, pos, left, seeked, mut buf)| async move {
        let mut f = f?;
        if left == 0 {
            return None;
        }
        if !seeked {
            if let Err(e) = f.seek(std::io::SeekFrom::Start(pos)).await {
                return Some((Err(e), (None, pos, 0, true, buf)));
            }
        }
        let want = (CHUNK as u64).min(left) as usize;
        buf.reserve(want);
        match f.read_buf(&mut (&mut buf).limit(want)).await {
            Ok(0) => None,
            Ok(k) => {
                let chunk = buf.split().freeze();
                Some((Ok(chunk), (Some(f), pos + k as u64, left - k as u64, true, buf)))
            }
            Err(e) => Some((Err(e), (None, pos, 0, true, buf))),
        }
    })
}

const QUOTE_SET: &percent_encoding::AsciiSet =
    &percent_encoding::NON_ALPHANUMERIC.remove(b'_').remove(b'.').remove(b'-').remove(b'~');

pub fn content_disposition(filename: &str) -> String {
    let plain: String = filename
        .chars()
        .map(|c| if c.is_ascii() && (c.is_ascii_alphanumeric() || "._- ".contains(c)) { c } else { '_' })
        .take(120)
        .collect();
    let plain = if plain.is_empty() { "file".to_string() } else { plain };
    let q: String = filename.chars().take(200).collect();
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        percent_encoding::utf8_percent_encode(&q, QUOTE_SET)
    )
}

/// file 의 [offset, offset+length) 구간을 Range 규칙대로 보낸다.
#[allow(clippy::too_many_arguments)]
pub fn respond(
    headers_in: &HeaderMap,
    is_head: bool,
    file: std::fs::File,
    offset: u64,
    length: u64,
    mime: &str,
    tag: &str,
    filename: Option<&str>,
) -> Response {
    let etag = format!("\"{}\"", &crate::util::sha256_hex(tag.as_bytes())[..24]);
    let mut hs: Vec<(String, String)> = vec![
        ("Accept-Ranges".into(), "bytes".into()),
        ("ETag".into(), etag.clone()),
        ("Cache-Control".into(), "private, no-cache".into()),
        ("Vary".into(), "Cookie".into()),
        ("X-Content-Type-Options".into(), "nosniff".into()),
    ];
    let mut mime = mime.to_string();
    if let Some(f) = filename.filter(|f| !f.is_empty()) {
        hs.push(("Content-Disposition".into(), content_disposition(f)));
        let lower = f.to_lowercase();
        if lower.ends_with(".heic") || lower.ends_with(".heif") {
            mime = "application/octet-stream".into();
        }
    }
    let h = |k: &str| headers_in.get(k).and_then(|v| v.to_str().ok()).map(|s| s.to_string());
    let build = |status: u16, hs: &Vec<(String, String)>, body: Body| {
        let mut b = Response::builder().status(status);
        for (k, v) in hs {
            b = b.header(k.as_str(), v.as_str());
        }
        b.body(body).unwrap()
    };
    let if_range = h("if-range");
    let mut rng = RangeResult::None;
    if if_range.as_deref().map(|s| s.is_empty() || s.trim() == etag).unwrap_or(true) {
        rng = parse_range(h("range").as_deref(), length);
    }
    if let RangeResult::Unsatisfiable = rng {
        let mut hs2 = hs.clone();
        hs2.push(("Content-Range".into(), format!("bytes */{length}")));
        return build(416, &hs2, Body::empty());
    }
    if matches!(rng, RangeResult::None)
        && h("if-none-match").map(|s| s.trim() == etag).unwrap_or(false)
        && h("range").map(|s| s.is_empty()).unwrap_or(true)
    {
        return build(304, &hs, Body::empty());
    }
    let (start, end, status) = match rng {
        RangeResult::Range(a, b) => (a, b, 206),
        _ => (0, length.saturating_sub(1), 200),
    };
    let n = if length == 0 { 0 } else { end - start + 1 };
    hs.push(("Content-Length".into(), n.to_string()));
    if status == 206 {
        hs.push(("Content-Range".into(), format!("bytes {start}-{end}/{length}")));
    }
    hs.push(("Content-Type".into(), mime));
    if is_head {
        return build(status, &hs, Body::empty());
    }
    build(status, &hs, body_stream(file, offset + start, n))
}

// ---------------------------------------------------------------- originals

pub const VIDEO_SQL: &str = "SELECT folder_id, source_key, relative_path, media_type, file_size, mtime_ns, file_ino, status, mime_type FROM assets WHERE id = %s";
pub const MOTION_SQL: &str = "SELECT a.folder_id, a.source_key, a.relative_path, a.file_size, a.mtime_ns, a.file_ino, a.status, \
    a.motion_status, a.motion_source, a.motion_offset, a.motion_length, a.motion_mime, \
    v.folder_id, v.source_key, v.relative_path, v.file_size, v.mtime_ns, v.file_ino, v.status \
    FROM assets a LEFT JOIN assets v ON v.id = a.motion_asset_id WHERE a.id = %s";

pub fn sql_for(kind: &str) -> &'static str {
    match kind {
        "motion" | "live" => MOTION_SQL,
        _ => VIDEO_SQL,
    }
}

const MP4_FAMILY: [&str; 5] = ["video/quicktime", "video/x-m4v", "video/x-quicktime", "video/mp4v-es", "application/mp4"];

pub fn web_mime(mime: Option<&str>) -> String {
    let m = mime.unwrap_or("").split(';').next().unwrap_or("").trim().to_lowercase();
    if m.is_empty() || m == "application/octet-stream" {
        return "video/mp4".into();
    }
    if MP4_FAMILY.contains(&m.as_str()) {
        "video/mp4".into()
    } else {
        m
    }
}

pub fn sign(secret: &str, kind: &str, asset_id: &str, exp: i64) -> String {
    let key = crate::util::sha256(format!("gallery-media|{secret}").as_bytes());
    crate::util::hmac_hex(&key, format!("{kind}|{asset_id}|{exp}").as_bytes())
}

pub fn verify(secret: &str, kind: &str, asset_id: &str, exp: i64, sig: &str, now: f64) -> bool {
    if !KINDS.contains(&kind) || !((now - 5.0) <= exp as f64 && exp as f64 <= now + SIGN_TTL as f64 + 5.0) {
        return false;
    }
    crate::util::ct_eq(&sign(secret, kind, asset_id, exp), sig)
}

pub struct Target {
    pub file: std::fs::File,
    pub offset: u64,
    pub length: u64,
    pub mime: String,
    pub tag: String,
    pub filename: Option<String>,
}

fn last_name(rel: &str) -> String {
    rel.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string()
}

/// row = VIDEO_SQL
pub fn video_target(settings: &Settings, asset_id: &str, r: &tokio_postgres::Row) -> Result<Target, ApiError> {
    let (skey, rel, kind, size, mtime, ino, status, mime) = (r.s(1), r.s(2), r.s(3), r.oi64(4), r.oi64(5), r.oi64(6), r.s(7), r.os(8));
    let (Some(size), Some(mtime)) = (size, mtime) else { return Err(not_found("not_playable_row")) };
    if kind != "video" || !VISIBLE_STATUSES.contains(&status.as_str()) || size <= 0 {
        return Err(not_found("not_playable_row"));
    }
    let file = open_checked(&full_path(settings, &skey, &rel)?, size, mtime, ino)?;
    Ok(Target {
        file,
        offset: 0,
        length: size as u64,
        mime: web_mime(mime.as_deref()),
        tag: format!("v|{asset_id}|{size}|{mtime}"),
        filename: Some(last_name(&rel)),
    })
}

pub fn original_target(settings: &Settings, asset_id: &str, r: &tokio_postgres::Row) -> Result<Target, ApiError> {
    let (skey, rel, kind, size, mtime, ino, status, mime) = (r.s(1), r.s(2), r.s(3), r.oi64(4), r.oi64(5), r.oi64(6), r.s(7), r.os(8));
    let (Some(size), Some(mtime)) = (size, mtime) else { return Err(not_found("not_downloadable_row")) };
    if !(kind == "image" || kind == "video") || !VISIBLE_STATUSES.contains(&status.as_str()) || size <= 0 {
        return Err(not_found("not_downloadable_row"));
    }
    let file = open_checked(&full_path(settings, &skey, &rel)?, size, mtime, ino)?;
    let m = if kind == "video" {
        web_mime(mime.as_deref())
    } else {
        let m = mime.unwrap_or_default().split(';').next().unwrap_or("").trim().to_lowercase();
        if m.is_empty() {
            "application/octet-stream".into()
        } else {
            m
        }
    };
    Ok(Target {
        file,
        offset: 0,
        length: size as u64,
        mime: m,
        tag: format!("o|{asset_id}|{size}|{mtime}"),
        filename: Some(last_name(&rel)),
    })
}

/// row = MOTION_SQL
pub fn motion_target(settings: &Settings, asset_id: &str, r: &tokio_postgres::Row) -> Result<Target, ApiError> {
    let fid = r.oi64(0);
    let (skey, rel, size, mtime, ino, status) = (r.s(1), r.s(2), r.oi64(3), r.oi64(4), r.oi64(5), r.os(6).unwrap_or_default());
    let (mstatus, msrc, moff, mlen, mmime) = (r.os(7), r.os(8), r.v(9), r.v(10), r.os(11));
    let (vfid, vkey, vrel, vsize, vmtime, vino, vstatus) = (r.oi64(12), r.os(13), r.os(14), r.oi64(15), r.oi64(16), r.oi64(17), r.os(18));
    if !VISIBLE_STATUSES.contains(&status.as_str()) || mstatus.as_deref() != Some("supported") {
        return Err(not_found(format!(
            "motion_row:status={status},motion_status={}",
            mstatus.as_deref().unwrap_or("None")
        )));
    }
    match msrc.as_deref() {
        Some("embedded_range") => {
            let moff_i = if let crate::db::Val::Int(i) = moff { Some(i) } else { None };
            let mlen_i = if let crate::db::Val::Int(i) = mlen { Some(i) } else { None };
            let ok = match (size, mtime, &mmime, moff_i, mlen_i) {
                (Some(sz), Some(_), Some(mm), Some(o), Some(l)) => !mm.is_empty() && o >= 0 && l > 0 && o + l <= sz,
                _ => false,
            };
            if !ok {
                return Err(not_found(format!(
                    "motion_range:size={:?},off={:?},len={:?},mime={:?}",
                    size, moff_i, mlen_i, mmime
                )));
            }
            let (size, mtime) = (size.unwrap(), mtime.unwrap());
            let (o, l) = (moff_i.unwrap(), mlen_i.unwrap());
            let file = open_checked(&full_path(settings, &skey, &rel)?, size, mtime, ino)?;
            Ok(Target {
                file,
                offset: o as u64,
                length: l as u64,
                mime: web_mime(mmime.as_deref()),
                tag: format!("m|{asset_id}|{size}|{mtime}|{o}|{l}"),
                filename: None,
            })
        }
        Some("sidecar_file") => {
            let same_folder = vfid == fid;
            let same_source = vkey.as_deref() == Some(skey.as_str());
            let pair_ok = vstatus.as_deref().map(|s| VISIBLE_STATUSES.contains(&s)).unwrap_or(false);
            if !same_folder || !same_source || !pair_ok || vsize.unwrap_or(0) == 0 || vmtime.is_none() {
                return Err(not_found(format!(
                    "motion_pair:same_folder={},same_source={},pair_status={}",
                    py_bool(same_folder),
                    py_bool(same_source),
                    vstatus.as_deref().unwrap_or("None")
                )));
            }
            let (vsize, vmtime) = (vsize.unwrap(), vmtime.unwrap());
            let vrel = vrel.unwrap_or_default();
            let file = open_checked(&full_path(settings, vkey.as_deref().unwrap_or(""), &vrel)?, vsize, vmtime, vino)?;
            Ok(Target {
                file,
                offset: 0,
                length: vsize as u64,
                mime: web_mime(mmime.as_deref()),
                tag: format!("s|{asset_id}|{vsize}|{vmtime}"),
                filename: Some(last_name(&vrel)),
            })
        }
        other => Err(not_found(format!("motion_source:{}", other.unwrap_or("None")))),
    }
}

fn py_bool(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn r(h: &str, len: u64) -> Option<(u64, u64)> {
        match parse_range(Some(h), len) {
            RangeResult::Range(a, b) => Some((a, b)),
            _ => None,
        }
    }

    #[test]
    fn range_basic_forms() {
        assert_eq!(r("bytes=0-", 100), Some((0, 99)));
        assert_eq!(r("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(r("bytes=90-500", 100), Some((90, 99))); // 끝은 파일 길이로 자른다
        assert_eq!(r("bytes=-10", 100), Some((90, 99)));
        assert_eq!(r("bytes=-500", 100), Some((0, 99)));
    }

    #[test]
    fn range_rejections() {
        assert!(matches!(parse_range(Some("bytes=-0"), 100), RangeResult::Unsatisfiable));
        assert!(matches!(parse_range(Some("bytes=100-"), 100), RangeResult::Unsatisfiable));
        assert!(matches!(parse_range(Some("bytes=150-160"), 100), RangeResult::Unsatisfiable));
        // end < start 는 범위 무시(전체 응답)
        assert!(matches!(parse_range(Some("bytes=20-10"), 100), RangeResult::None));
        for bad in ["bytes=-", "bytes=a-b", "items=0-1", "bytes=0-1,5-6", "0-1", "", "bytes=1"] {
            assert!(matches!(parse_range(Some(bad), 100), RangeResult::None), "{bad:?}");
        }
        assert!(matches!(parse_range(None, 100), RangeResult::None));
        assert!(matches!(parse_range(Some("bytes=0-"), 0), RangeResult::None));
        // 숫자가 u64 를 넘으면 범위를 벗어난 것으로 본다
        assert!(matches!(parse_range(Some("bytes=99999999999999999999999-"), 100), RangeResult::Unsatisfiable));
    }

    #[test]
    fn full_path_rejects_escapes() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("a")).unwrap();
        std::fs::write(outside.path().join("secret.txt"), b"s").unwrap();
        symlink(outside.path(), root.path().join("escape")).unwrap(); // 루트 밖을 가리키는 폴더 링크
        symlink(root.path().join("a"), root.path().join("inner")).unwrap(); // 루트 안을 가리키는 링크는 허용
        let st = crate::config::test_settings(root.path().to_str().unwrap());

        assert!(full_path(&st, "shared", "a/x.jpg").is_ok());
        assert!(full_path(&st, "shared", "inner/x.jpg").is_ok());
        for bad in ["", "..", "../x", "a/../../x", "/etc/passwd", "a//b", "a/./b", "./a", "a\0b", "escape/secret.txt"] {
            let rel = bad.replace("\\0", "\0");
            assert!(full_path(&st, "shared", &rel).is_err(), "{bad:?} 는 거부되어야 한다");
        }
        // 없는 중간 폴더(escape/sub)는 full_path 가 막지 않지만, 그 경로는 열 수 없어 open_checked 에서 404 가 된다
        let p = full_path(&st, "shared", "escape/sub/x").unwrap();
        assert!(open_checked(&p, 1, 0, None).is_err());
        assert!(full_path(&st, "nope", "a/x.jpg").is_err());
    }

    #[test]
    fn verify_window_and_tampering() {
        let (sec, id) = ("test-secret-test-secret-test-secret-xx", "11111111-2222-3333-4444-555555555555");
        let now = 10_000.0;
        let sig = |kind: &str, exp: i64| sign(sec, kind, id, exp);
        // 경계: 지난 5초까지, 앞으로 TTL+5초까지
        assert!(verify(sec, "video", id, 9_996, &sig("video", 9_996), now));
        assert!(!verify(sec, "video", id, 9_994, &sig("video", 9_994), now));
        assert!(verify(sec, "video", id, 10_000 + SIGN_TTL + 5, &sig("video", 10_000 + SIGN_TTL + 5), now));
        assert!(!verify(sec, "video", id, 10_000 + SIGN_TTL + 6, &sig("video", 10_000 + SIGN_TTL + 6), now));
        let exp = 10_010;
        let good = sig("video", exp);
        assert!(verify(sec, "video", id, exp, &good, now));
        // kind·asset·exp·비밀키·서명 변조
        assert!(!verify(sec, "original", id, exp, &good, now));
        assert!(!verify(sec, "video", "11111111-2222-3333-4444-555555555556", exp, &good, now));
        assert!(!verify(sec, "video", id, exp + 1, &good, now));
        assert!(!verify("other-secret-other-secret-other-secret", "video", id, exp, &good, now));
        let mut t = good.clone();
        t.replace_range(0..1, if t.starts_with('0') { "1" } else { "0" });
        assert!(!verify(sec, "video", id, exp, &t, now));
        assert!(!verify(sec, "video", id, exp, "", now));
        // 알 수 없는 kind
        assert!(!verify(sec, "admin", id, exp, &sig("admin", exp), now));
    }

    #[test]
    fn open_checked_detects_changes_and_links() {
        use std::os::unix::fs::MetadataExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f.bin");
        std::fs::write(&p, b"hello world").unwrap();
        let m = std::fs::metadata(&p).unwrap();
        let (size, mt, ino) = (m.size() as i64, m.mtime() * 1_000_000_000 + m.mtime_nsec(), m.ino() as i64);

        assert!(open_checked(&p, size, mt, Some(ino)).is_ok());
        assert!(open_checked(&p, size, mt, None).is_ok());
        assert!(open_checked(&p, size + 1, mt, Some(ino)).is_err(), "크기 변경");
        assert!(open_checked(&p, size, mt + 1, Some(ino)).is_err(), "mtime 변경");
        assert!(open_checked(&p, size, mt, Some(ino + 1)).is_err(), "inode 변경");
        assert!(open_checked(&d.path().join("none"), size, mt, None).is_err(), "없는 파일");
        assert!(open_checked(d.path(), size, mt, None).is_err(), "폴더는 파일이 아니다");
        // 마지막 요소가 심볼릭 링크면 열지 않는다 (O_NOFOLLOW)
        let l = d.path().join("link.bin");
        symlink(&p, &l).unwrap();
        assert!(open_checked(&l, size, mt, Some(ino)).is_err(), "심볼릭 링크");
    }
}
