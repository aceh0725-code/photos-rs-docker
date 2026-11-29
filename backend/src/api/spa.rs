//! 빌드된 화면(SPA) 파일 제공. 없는 경로는 index.html 로 돌려주되 /api, /healthz 는 404 로 둔다.
//! 해시가 붙은 /assets/* 는 오래 캐시하고 index.html 은 항상 다시 확인한다. 미리 만든 .gz 가 있으면 그것을 보낸다.
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, Method, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::web::{set_header, ApiError};

pub fn mime_for(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/vnd.microsoft.icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "pbf" => "application/x-protobuf",
        "wasm" => "application/wasm",
        "xml" => "text/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\\') || part.contains('\0') {
            return None;
        }
        p.push(part);
    }
    Some(p)
}

fn lookup(root: &Path, rel: &str) -> Option<PathBuf> {
    let p = safe_join(root, rel)?;
    if p.is_dir() {
        let idx = p.join("index.html");
        return idx.is_file().then_some(idx);
    }
    p.is_file().then_some(p)
}

fn http_date(t: std::time::SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Utc> = t.into();
    dt.format("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

pub async fn serve(root: String, req: Request) -> Response {
    let path = percent_encoding::percent_decode_str(req.uri().path()).decode_utf8_lossy().to_string();
    let rel = path.trim_start_matches('/').to_string();
    if root.is_empty() || rel.starts_with("api/") || rel == "api" || rel == "healthz" {
        return ApiError::new(404, "Not Found").into_response();
    }
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return ApiError::new(405, "Method Not Allowed").into_response();
    }
    let root_p = Path::new(&root);
    let (full, served) = match lookup(root_p, &rel) {
        Some(p) => (p, rel.clone()),
        None => match lookup(root_p, "index.html") {
            Some(p) => (p, "index.html".to_string()),
            None => return ApiError::new(404, "Not Found").into_response(),
        },
    };
    let Ok(meta) = std::fs::metadata(&full) else { return ApiError::new(404, "Not Found").into_response() };
    let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
    let secs = mtime.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let etag = format!("\"{}\"", &crate::util::sha256_hex(format!("{}-{}", crate::util::py_float(secs), meta.len()).as_bytes())[..32]);
    let last_mod = http_date(mtime);
    let headers = req.headers();
    let gz_ok = headers.get(header::ACCEPT_ENCODING).map(|v| v.as_bytes().windows(4).any(|w| w == b"gzip")).unwrap_or(false)
        && !headers.contains_key(header::RANGE);
    let not_modified = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).map(|v| v.split(',').any(|t| t.trim().trim_start_matches("W/") == etag)).unwrap_or(false);
    let ctype = mime_for(&full);
    let mut resp = if not_modified {
        let mut r = Response::builder().status(StatusCode::NOT_MODIFIED).body(Body::empty()).unwrap();
        set_header(&mut r, "ETag", &etag);
        set_header(&mut r, "Vary", "Accept-Encoding");
        r
    } else {
        let gz_path = PathBuf::from(format!("{}.gz", full.display()));
        let use_gz = gz_ok && gz_path.is_file();
        let file = if use_gz { &gz_path } else { &full };
        let data = match tokio::fs::read(file).await {
            Ok(d) => d,
            Err(_) => return ApiError::new(404, "Not Found").into_response(),
        };
        let len = data.len();
        let body = if req.method() == Method::HEAD { Body::empty() } else { Body::from(data) };
        let mut r = Response::builder().status(200).header(header::CONTENT_TYPE, ctype).header(header::CONTENT_LENGTH, len).body(body).unwrap();
        set_header(&mut r, "ETag", &etag);
        set_header(&mut r, "Last-Modified", &last_mod);
        if use_gz {
            set_header(&mut r, "Content-Encoding", "gzip");
        } else {
            set_header(&mut r, "Accept-Ranges", "bytes");
        }
        set_header(&mut r, "Vary", "Accept-Encoding");
        r
    };
    let cc = if served.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else if served.starts_with("maps/") || served.starts_with("fonts/") || served.starts_with("vendor/") {
        "public, max-age=2592000"
    } else {
        "no-cache"
    };
    set_header(&mut resp, "Cache-Control", cc);
    resp
}
