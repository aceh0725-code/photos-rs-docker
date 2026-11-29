//! 파생 이미지 규격과 cache_key (예전 app/derivatives.py). 생성(worker)과 전달(api)이 같은 계산을 쓴다.

pub const TRANSFORM_VERSION: i64 = 1;
pub const JPEG_QUALITY: u8 = 82;
pub const WEBP_QUALITY: f32 = 80.0;
pub const WEBP_MIN_SIZE: i64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Spec {
    pub type_: &'static str,
    pub size: i64,
}

// 320 은 만들지 않는다 (0.55.5): 화면은 480 을 받아 작게 보여 준다. 예전에 만든 320 파일은 정리 때 지워진다.
pub const IMAGE_SPECS: [Spec; 4] = [
    Spec { type_: "thumb", size: 160 },
    Spec { type_: "thumb", size: 480 },
    Spec { type_: "mid", size: 1080 },
    Spec { type_: "preview", size: 1600 },
];
pub const VIDEO_SPECS: [Spec; 4] = [
    Spec { type_: "thumb", size: 160 },
    Spec { type_: "thumb", size: 480 },
    Spec { type_: "mid", size: 1080 },
    Spec { type_: "poster", size: 1600 },
];

pub fn specs(kind: &str) -> Option<&'static [Spec]> {
    match kind {
        "image" => Some(&IMAGE_SPECS),
        "video" => Some(&VIDEO_SPECS),
        _ => None,
    }
}

/// (품질, 색 해상도: 0 = 4:4:4, 1 = 4:2:2, 2 = 4:2:0)
pub fn encode_params(spec: &Spec) -> (u8, u8) {
    if spec.type_ == "thumb" && spec.size <= 160 {
        return (90, 0);
    }
    if spec.type_ == "thumb" && spec.size <= 320 {
        return (85, 0);
    }
    if spec.type_ == "thumb" {
        return (85, 1);
    }
    (JPEG_QUALITY, 2)
}

pub fn is_webp(spec: &Spec) -> bool {
    spec.size >= WEBP_MIN_SIZE
}

pub fn cache_key(source_key: &str, file_ino: Option<i64>, rel: &str, file_size: i64, mtime_ns: i64, spec: &Spec) -> String {
    let identity = match file_ino {
        Some(i) => format!("ino:{i}"),
        None => format!("path:{rel}"),
    };
    let raw = [
        source_key.to_string(),
        identity,
        file_size.to_string(),
        mtime_ns.to_string(),
        spec.type_.to_string(),
        format!("{}x{}", spec.size, spec.size),
        format!("v{TRANSFORM_VERSION}"),
    ]
    .join("|");
    crate::util::sha256_hex(raw.as_bytes())
}

pub fn storage_relpath(key: &str, spec: &Spec) -> String {
    let ext = if is_webp(spec) { "webp" } else { "jpg" };
    format!("{}/{}/{}/{}.{}", spec.type_, &key[..2], &key[2..4], key, ext)
}

pub fn media_type_for(relpath: &str) -> &'static str {
    if relpath.ends_with(".webp") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

pub fn shard_dir_ok(rel: &str) -> bool {
    re!(r"^(thumb|mid|preview|poster)/[0-9a-f]{2}/[0-9a-f]{2}$").is_match(rel)
}

pub fn cache_file_ok(rel: &str) -> bool {
    re!(r"^(thumb|mid|preview|poster)/[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]{64}\.(jpg|webp)$").is_match(rel)
}

/// DB 의 상대 경로를 실제 파일 경로로. 규격에 맞지 않거나 캐시 루트 밖이면 None.
pub fn resolve_cache_path(root: &str, relpath: &str) -> Option<String> {
    if !cache_file_ok(relpath) {
        return None;
    }
    let root_real = std::fs::canonicalize(root).ok()?;
    let joined = root_real.join(relpath);
    let path = std::fs::canonicalize(&joined).unwrap_or(joined);
    if path.starts_with(&root_real) && path != root_real {
        Some(path.to_string_lossy().into_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key() {
        let s = Spec { type_: "thumb", size: 320 };
        let k = cache_key("photo", Some(5), "a/b.jpg", 10, 20, &s);
        // python: hashlib.sha256(b"photo|ino:5|10|20|thumb|320x320|v1").hexdigest()
        assert_eq!(k, crate::util::sha256_hex(b"photo|ino:5|10|20|thumb|320x320|v1"));
        assert!(storage_relpath(&k, &s).ends_with(".jpg"));
        assert!(cache_file_ok(&storage_relpath(&k, &Spec { type_: "preview", size: 1600 })));
    }
}
