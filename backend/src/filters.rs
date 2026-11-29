//! 감시 대상 필터 (예전 watcher/filters.py). 경로는 소스 루트 기준 '/' 구분 상대 경로다.

pub const IGNORED_DIR_NAMES: [&str; 4] = ["@eaDir", "#recycle", "#snapshot", "@tmp"];
const TEMP_SUFFIXES: [&str; 3] = [".part", ".tmp", ".crdownload"];
const IMAGE_EXTENSIONS: [&str; 12] = [".jpg", ".jpeg", ".png", ".gif", ".webp", ".heic", ".heif", ".avif", ".bmp", ".tif", ".tiff", ".dng"];
const VIDEO_EXTENSIONS: [&str; 7] = [".mp4", ".mov", ".m4v", ".avi", ".mkv", ".webm", ".3gp"];

/// Synology 시스템 폴더, 숨김 항목, 임시 파일이면 true. 경로의 어느 구간이든 해당하면 무시한다.
pub fn is_ignored(rel: &str) -> bool {
    if rel.is_empty() {
        return false;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    for p in &parts {
        if IGNORED_DIR_NAMES.contains(p) || p.starts_with('.') {
            return true;
        }
    }
    let last = parts[parts.len() - 1].to_lowercase();
    TEMP_SUFFIXES.iter().any(|s| last.ends_with(s))
}

/// 확장자 기준으로 "image" | "video" | None.
pub fn media_kind(rel: &str) -> Option<&'static str> {
    let ext = match rel.rfind('.') {
        Some(i) => rel[i..].to_lowercase(),
        None => String::new(),
    };
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        Some("image")
    } else if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        Some("video")
    } else {
        None
    }
}

pub fn is_media(rel: &str) -> bool {
    media_kind(rel).is_some()
}
