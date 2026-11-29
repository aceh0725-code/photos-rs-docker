//! HTTP 공통 도구: 오류 응답, 요청 문맥(Ctx), 세션·CSRF·Origin 검사 (예전 FastAPI 의 deps.py 역할).
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value as J};

use crate::api::AppState;
use crate::db::{self, Db, DbError};
use crate::sessions::{self, AppSession};

// ---------------------------------------------------------------- 오류

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub detail: J,
    pub headers: Vec<(String, String)>,
    pub why: Option<String>,
}

impl ApiError {
    pub fn new(status: u16, detail: impl Into<J>) -> Self {
        ApiError { status: StatusCode::from_u16(status).unwrap(), detail: detail.into(), headers: vec![], why: None }
    }
    pub fn header(mut self, k: &str, v: impl Into<String>) -> Self {
        self.headers.push((k.to_string(), v.into()));
        self
    }
    pub fn why(mut self, w: impl Into<String>) -> Self {
        self.why = Some(w.into());
        self
    }
    pub fn not_found() -> Self {
        Self::new(404, "not found")
    }
    pub fn unprocessable(msg: &str) -> Self {
        Self::new(422, json!([{"type": "value_error", "loc": [], "msg": msg}]))
    }
    pub fn busy() -> Self {
        Self::new(503, "busy").header("Retry-After", "2").header("Cache-Control", "no-store")
    }
}

pub fn err<T>(status: u16, detail: &str) -> Result<T, ApiError> {
    Err(ApiError::new(status, detail))
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        if let Some(a) = e.downcast_ref::<ApiErrorWrap>() {
            return a.0.clone_err();
        }
        if db::is_pool_timeout(&e) {
            tracing::warn!("database busy: no free connection after 10s");
            return ApiError::busy();
        }
        tracing::error!("unhandled error ({e:#})");
        ApiError::new(500, "internal error").header("Cache-Control", "no-store")
    }
}

impl From<DbError> for ApiError {
    fn from(e: DbError) -> Self {
        ApiError::from(anyhow::Error::from(e))
    }
}

impl ApiError {
    fn clone_err(&self) -> ApiError {
        ApiError { status: self.status, detail: self.detail.clone(), headers: self.headers.clone(), why: self.why.clone() }
    }
}

/// anyhow 안에 ApiError 를 실어 보내기 위한 포장
#[derive(Debug)]
pub struct ApiErrorWrap(pub ApiError);
impl std::fmt::Display for ApiErrorWrap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "http {}", self.0.status)
    }
}
impl std::error::Error for ApiErrorWrap {}

pub fn http_err(status: u16, detail: &str) -> anyhow::Error {
    anyhow::Error::new(ApiErrorWrap(ApiError::new(status, detail)))
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = serde_json::to_vec(&json!({"detail": self.detail})).unwrap_or_default();
        let mut r = Response::builder().status(self.status).header(header::CONTENT_TYPE, "application/json");
        for (k, v) in &self.headers {
            r = r.header(k.as_str(), v.as_str());
        }
        let mut resp = r.body(Body::from(body)).unwrap();
        if let Some(w) = self.why {
            if let Ok(v) = HeaderValue::from_str(&w) {
                resp.extensions_mut().insert(Why(v));
            }
        }
        resp
    }
}

/// 404 이유 (media 서버가 X-Media-Why 로 내보낸다)
#[derive(Clone)]
pub struct Why(pub HeaderValue);

pub type ApiResult<T = Response> = Result<T, ApiError>;

// ---------------------------------------------------------------- 응답

pub fn json_response(v: &J) -> Response {
    json_status(200, v)
}

pub fn json_status(status: u16, v: &J) -> Response {
    let body = serde_json::to_vec(v).unwrap_or_default();
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

pub fn json_with(v: &J, headers: &[(&str, &str)]) -> Response {
    let mut r = json_response(v);
    for (k, val) in headers {
        set_header(&mut r, k, val);
    }
    r
}

pub fn set_header(r: &mut Response, k: &str, v: &str) {
    if let (Ok(n), Ok(val)) = (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(v)) {
        r.headers_mut().insert(n, val);
    }
}

pub fn no_content() -> Response {
    Response::builder().status(204).body(Body::empty()).unwrap()
}

pub fn status_only(status: u16) -> Response {
    Response::builder().status(status).body(Body::empty()).unwrap()
}

// ---------------------------------------------------------------- 쿠키

/// 세션 쿠키 이름. 같은 주소(포트만 다름)에 다른 설치본을 같이 띄우면 쿠키가 겹쳐
/// 한쪽에 로그인할 때 다른 쪽이 로그아웃되므로 APP_COOKIE_NAME 으로 바꿀 수 있다.
pub fn cookie_name(secure: bool) -> &'static str {
    static NAMES: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    let (s, p) = NAMES.get_or_init(|| {
        let base: String = std::env::var("APP_COOKIE_NAME")
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if base.is_empty() {
            ("__Host-gallery".into(), "gallery_session".into())
        } else {
            (format!("__Host-{base}"), format!("{base}_session"))
        }
    });
    if secure {
        s
    } else {
        p
    }
}

pub fn parse_cookies(headers: &HeaderMap) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for v in headers.get_all(header::COOKIE) {
        if let Ok(s) = v.to_str() {
            for part in s.split(';') {
                if let Some((k, val)) = part.split_once('=') {
                    let k = k.trim();
                    let mut val = val.trim();
                    if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
                        val = &val[1..val.len() - 1];
                    }
                    out.entry(k.to_string()).or_insert_with(|| val.to_string());
                }
            }
        }
    }
    out
}

/// Starlette set_cookie 와 같은 모양
#[allow(clippy::too_many_arguments)]
pub fn set_cookie(
    r: &mut Response,
    name: &str,
    value: &str,
    max_age: Option<i64>,
    path: &str,
    httponly: bool,
    secure: bool,
    samesite: &str,
) {
    let mut c = format!("{name}={value}");
    if let Some(m) = max_age {
        c.push_str(&format!("; Max-Age={m}"));
        if m <= 0 {
            c.push_str("; expires=Thu, 01 Jan 1970 00:00:00 GMT");
        } else {
            let exp = chrono::Utc::now() + chrono::Duration::seconds(m);
            c.push_str(&format!("; expires={}", exp.format("%a, %d %b %Y %H:%M:%S GMT")));
        }
    }
    if httponly {
        c.push_str("; HttpOnly");
    }
    c.push_str(&format!("; Path={path}"));
    c.push_str(&format!("; SameSite={samesite}"));
    if secure {
        c.push_str("; Secure");
    }
    if let Ok(v) = HeaderValue::from_str(&c) {
        r.headers_mut().append(header::SET_COOKIE, v);
    }
}

pub fn delete_cookie(r: &mut Response, name: &str, path: &str, httponly: bool, secure: bool, samesite: &str) {
    set_cookie(r, name, "\"\"", Some(0), path, httponly, secure, samesite);
}

// ---------------------------------------------------------------- 요청 문맥

#[derive(Clone)]
pub struct Ctx {
    pub st: Arc<AppState>,
    pub method: Method,
    pub uri: Uri,
    pub headers: HeaderMap,
    pub query: Vec<(String, String)>,
    pub client_ip: Option<String>,
    pub cookie_map: std::sync::OnceLock<HashMap<String, String>>,
}

pub const UNSAFE_METHODS: [&str; 4] = ["POST", "PUT", "PATCH", "DELETE"];
pub const CSRF_HEADER: &str = "x-csrf-token";

impl<S: Send + Sync> FromRequestParts<S> for Ctx {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _s: &S) -> Result<Self, Self::Rejection> {
        let st = parts.extensions.get::<Arc<AppState>>().cloned().ok_or_else(|| ApiError::new(500, "internal error"))?;
        let query: Vec<(String, String)> = parts
            .uri
            .query()
            .map(|q| form_urlencoded::parse(q.as_bytes()).into_owned().collect())
            .unwrap_or_default();
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string());
        let client_ip = client_ip(peer, &parts.headers);
        Ok(Ctx { st, method: parts.method.clone(), uri: parts.uri.clone(), headers: parts.headers.clone(), query, client_ip, cookie_map: Default::default() })
    }
}

/// 믿는 프록시 목록 항목 하나와 IP 가 맞는지: "*", 정확한 IP, CIDR(예: 172.16.0.0/12, fd00::/8)
fn ip_matches(rule: &str, ip: &str) -> bool {
    use std::net::IpAddr;
    let rule = rule.trim();
    if rule == "*" || rule == ip {
        return true;
    }
    let Ok(addr) = ip.parse::<IpAddr>() else { return false };
    let (base, bits) = match rule.split_once('/') {
        Some((b, n)) => match (b.parse::<IpAddr>(), n.parse::<u32>()) {
            (Ok(b), Ok(n)) => (b, n),
            _ => return false,
        },
        None => return rule.parse::<IpAddr>().map(|r| r == addr).unwrap_or(false),
    };
    match (base, addr) {
        (IpAddr::V4(b), IpAddr::V4(a)) if bits <= 32 => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(b) & mask == u32::from(a) & mask
        }
        (IpAddr::V6(b), IpAddr::V6(a)) if bits <= 128 => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(b) & mask == u128::from(a) & mask
        }
        _ => false,
    }
}

/// uvicorn --proxy-headers --forwarded-allow-ips 와 같은 규칙: 믿는 프록시에서 온 요청이면 X-Forwarded-For 를 쓴다.
/// 믿는 목록: 쉼표로 나눈 "*", IP, CIDR.
#[cfg(test)]
fn client_ip_with(allow: &str, peer: Option<String>, xff: Option<&str>) -> Option<String> {
    client_ip_trusted(&parse_allow(allow), peer, xff)
}

/// FORWARDED_ALLOW_IPS 를 쉼표로 나눈 목록으로
fn parse_allow(allow: &str) -> Vec<String> {
    allow.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn client_ip_trusted(trusted: &[String], peer: Option<String>, xff: Option<&str>) -> Option<String> {
    let is_trusted = |ip: &str| trusted.iter().any(|t| ip_matches(t, ip));
    let peer = peer?;
    if !is_trusted(&peer) {
        return Some(peer);
    }
    if let Some(xff) = xff {
        // IP 로 읽히지 않는 값(깨진 헤더·임의 문자열)은 버린다: 세션 목록·로그인 제한에 아무 글자나 들어가지 않게
        let hops: Vec<&str> = xff.split(',').map(|s| s.trim()).filter(|s| s.parse::<std::net::IpAddr>().is_ok()).collect();
        for h in hops.iter().rev() {
            if !is_trusted(h) {
                return Some(h.to_string());
            }
        }
        if let Some(first) = hops.first() {
            return Some(first.to_string());
        }
    }
    Some(peer)
}

fn client_ip(peer: Option<String>, headers: &HeaderMap) -> Option<String> {
    // 환경변수는 시작 뒤 처음 쓸 때 한 번만 읽고 나눈다 (요청마다 읽지 않는다)
    static TRUSTED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let trusted = TRUSTED.get_or_init(|| parse_allow(&std::env::var("FORWARDED_ALLOW_IPS").unwrap_or_else(|_| "127.0.0.1".into())));
    client_ip_trusted(trusted, peer, headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()))
}

impl Ctx {
    pub fn q(&self, k: &str) -> Option<String> {
        self.query.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone())
    }
    pub fn q_all(&self, k: &str) -> Vec<String> {
        self.query.iter().filter(|(a, _)| a == k).map(|(_, v)| v.clone()).collect()
    }
    /// 정수 쿼리 (형식이 틀리면 422)
    pub fn q_int(&self, k: &str, default: i64) -> ApiResult<i64> {
        match self.q(k) {
            None => Ok(default),
            Some(v) => v.trim().parse::<i64>().map_err(|_| ApiError::unprocessable(&format!("{k}: invalid integer"))),
        }
    }
    pub fn q_int_opt(&self, k: &str) -> ApiResult<Option<i64>> {
        match self.q(k) {
            None => Ok(None),
            Some(v) => v.trim().parse::<i64>().map(Some).map_err(|_| ApiError::unprocessable(&format!("{k}: invalid integer"))),
        }
    }
    pub fn q_float_opt(&self, k: &str) -> ApiResult<Option<f64>> {
        match self.q(k) {
            None => Ok(None),
            Some(v) => {
                let f = v.trim().parse::<f64>().map_err(|_| ApiError::unprocessable(&format!("{k}: invalid number")))?;
                if !f.is_finite() {
                    return Err(ApiError::unprocessable(&format!("{k}: invalid number")));
                }
                Ok(Some(f))
            }
        }
    }
    /// 범위 검사가 있는 정수 (FastAPI Query(ge, le))
    pub fn q_int_range(&self, k: &str, default: i64, ge: i64, le: i64) -> ApiResult<i64> {
        let v = self.q_int(k, default)?;
        if v < ge || v > le {
            return Err(ApiError::unprocessable(&format!("{k}: out of range")));
        }
        Ok(v)
    }
    pub fn q_bool(&self, k: &str, default: bool) -> ApiResult<bool> {
        match self.q(k) {
            None => Ok(default),
            Some(v) => match v.trim().to_lowercase().as_str() {
                "1" | "true" | "yes" | "on" | "t" | "y" => Ok(true),
                "0" | "false" | "no" | "off" | "f" | "n" => Ok(false),
                _ => Err(ApiError::unprocessable(&format!("{k}: invalid boolean"))),
            },
        }
    }
    pub fn header(&self, k: &str) -> Option<String> {
        self.headers.get(k).and_then(|v| v.to_str().ok()).map(|s| s.to_string())
    }
    /// 쿠키는 요청당 한 번만 읽어 둔다
    pub fn cookies(&self) -> &HashMap<String, String> {
        self.cookie_map.get_or_init(|| parse_cookies(&self.headers))
    }
    pub fn session_token(&self) -> Option<String> {
        self.cookies().get(cookie_name(self.st.settings.cookie_secure)).cloned()
    }
    pub async fn db(&self) -> Result<Db, ApiError> {
        db::get(&self.st.pool).await.map_err(ApiError::from)
    }
    pub async fn optional_session(&self, conn: &Db) -> ApiResult<Option<AppSession>> {
        Ok(self.st.sessions.authenticate(conn, self.session_token().as_deref()).await?)
    }
    pub async fn require_session(&self, conn: &Db) -> ApiResult<AppSession> {
        self.optional_session(conn).await?.ok_or_else(|| ApiError::new(401, "authentication required"))
    }
    pub fn check_origin(&self) -> ApiResult<()> {
        let origins = self.st.settings.app_origins();
        if !origins.is_empty() && UNSAFE_METHODS.contains(&self.method.as_str()) {
            if let Some(o) = self.header("origin") {
                if !origins.contains(&o.trim_end_matches('/').to_string()) {
                    tracing::warn!("origin not allowed: {o} (APP_BASE_URL: {})", origins.join(","));
                    return Err(ApiError::new(403, "origin not allowed"));
                }
            }
        }
        Ok(())
    }
    pub fn check_csrf(&self) -> ApiResult<()> {
        let token = self.session_token();
        let ok = match token {
            Some(t) => sessions::verify_csrf(&self.st.settings.session_secret, &t, self.header(CSRF_HEADER).as_deref()),
            None => false,
        };
        if !ok {
            return Err(ApiError::new(403, "invalid csrf token"));
        }
        Ok(())
    }
    /// ?scope=personal|shared|keys:<키,...> -> 소스 키 목록 (그 외는 None = 전체)
    pub fn scope_keys(&self) -> Option<Vec<String>> {
        crate::config::scope_keys(&self.st.settings, &self.q("scope")?)
    }
    pub fn is_head(&self) -> bool {
        self.method == Method::HEAD
    }
    pub fn path(&self) -> &str {
        self.uri.path()
    }
}

pub const SCOPE_SQL: &str = "AND (%(skeys)s::text[] IS NULL OR a.source_key = ANY(%(skeys)s))";

/// assets.placeholder (작은 JPEG) -> data URL
pub fn ph_url(b: Option<Vec<u8>>) -> J {
    match b {
        Some(b) if !b.is_empty() => J::String(format!("data:image/jpeg;base64,{}", crate::util::b64(&b))),
        _ => J::Null,
    }
}

// ---------------------------------------------------------------- 본문 검사 (pydantic 대신)

pub fn parse_json_body(bytes: &[u8]) -> ApiResult<J> {
    serde_json::from_slice::<J>(bytes).map_err(|_| ApiError::new(422, json!([{"type": "json_invalid", "loc": ["body"], "msg": "JSON decode error"}])))
}

pub fn body_obj(v: &J) -> ApiResult<&serde_json::Map<String, J>> {
    v.as_object().ok_or_else(|| ApiError::unprocessable("body must be an object"))
}

/// extra="forbid"
pub fn forbid_extra(o: &serde_json::Map<String, J>, allowed: &[&str]) -> ApiResult<()> {
    for k in o.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(ApiError::unprocessable(&format!("{k}: extra fields not permitted")));
        }
    }
    Ok(())
}

pub fn b_str(o: &serde_json::Map<String, J>, k: &str, required: bool, max_len: usize) -> ApiResult<Option<String>> {
    match o.get(k) {
        None => {
            if required {
                Err(ApiError::unprocessable(&format!("{k}: field required")))
            } else {
                Ok(None)
            }
        }
        Some(J::Null) if !required => Ok(None),
        Some(J::String(s)) => {
            if s.chars().count() > max_len {
                return Err(ApiError::unprocessable(&format!("{k}: too long")));
            }
            Ok(Some(s.clone()))
        }
        _ => Err(ApiError::unprocessable(&format!("{k}: must be a string"))),
    }
}

pub fn b_int(o: &serde_json::Map<String, J>, k: &str) -> ApiResult<Option<i64>> {
    match o.get(k) {
        None | Some(J::Null) => Ok(None),
        Some(J::Number(n)) if n.is_i64() => Ok(n.as_i64()),
        Some(J::Number(n)) if n.as_f64().map(|f| f.fract() == 0.0).unwrap_or(false) => Ok(n.as_f64().map(|f| f as i64)),
        Some(J::String(s)) => s.trim().parse().map(Some).map_err(|_| ApiError::unprocessable(&format!("{k}: must be an integer"))),
        _ => Err(ApiError::unprocessable(&format!("{k}: must be an integer"))),
    }
}

pub fn b_float(o: &serde_json::Map<String, J>, k: &str) -> ApiResult<Option<f64>> {
    match o.get(k) {
        None | Some(J::Null) => Ok(None),
        Some(J::Number(n)) => Ok(n.as_f64()),
        Some(J::String(s)) => s.trim().parse().map(Some).map_err(|_| ApiError::unprocessable(&format!("{k}: must be a number"))),
        _ => Err(ApiError::unprocessable(&format!("{k}: must be a number"))),
    }
}

pub fn b_bool(o: &serde_json::Map<String, J>, k: &str) -> ApiResult<Option<bool>> {
    match o.get(k) {
        None | Some(J::Null) => Ok(None),
        Some(J::Bool(b)) => Ok(Some(*b)),
        Some(J::Number(n)) if n.as_i64() == Some(0) || n.as_i64() == Some(1) => Ok(Some(n.as_i64() == Some(1))),
        Some(J::String(s)) => match s.to_lowercase().as_str() {
            "true" | "1" | "yes" | "on" | "t" | "y" => Ok(Some(true)),
            "false" | "0" | "no" | "off" | "f" | "n" => Ok(Some(false)),
            _ => Err(ApiError::unprocessable(&format!("{k}: must be a boolean"))),
        },
        _ => Err(ApiError::unprocessable(&format!("{k}: must be a boolean"))),
    }
}

/// UUID 목록 (pydantic list[uuid.UUID])
pub fn b_uuid_list(o: &serde_json::Map<String, J>, k: &str, required: bool, max_items: usize) -> ApiResult<Option<Vec<uuid::Uuid>>> {
    match o.get(k) {
        None | Some(J::Null) => {
            if required {
                Err(ApiError::unprocessable(&format!("{k}: field required")))
            } else {
                Ok(None)
            }
        }
        Some(J::Array(a)) => {
            if a.len() > max_items {
                return Err(ApiError::unprocessable(&format!("{k}: too many items")));
            }
            let mut out = Vec::with_capacity(a.len());
            for x in a {
                let s = x.as_str().ok_or_else(|| ApiError::unprocessable(&format!("{k}: invalid uuid")))?;
                out.push(parse_uuid_lenient(s).ok_or_else(|| ApiError::unprocessable(&format!("{k}: invalid uuid")))?);
            }
            Ok(Some(out))
        }
        _ => Err(ApiError::unprocessable(&format!("{k}: must be a list"))),
    }
}

/// 파이썬 uuid.UUID(str) 처럼 하이픈/중괄호/urn 표기를 받는다
pub fn parse_uuid_lenient(s: &str) -> Option<uuid::Uuid> {
    let t = s.trim();
    let t = t.strip_prefix("urn:uuid:").unwrap_or(t);
    let t = t.trim_start_matches('{').trim_end_matches('}');
    let hex: String = t.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    uuid::Uuid::parse_str(&hex).ok()
}

/// 경로의 asset_id (FastAPI 의 uuid.UUID 경로 매개변수: 틀리면 422)
pub fn path_uuid(s: &str) -> ApiResult<uuid::Uuid> {
    parse_uuid_lenient(s).ok_or_else(|| ApiError::unprocessable("invalid uuid"))
}

/// pydantic 의 datetime 처럼 받는다: ISO 8601 (시간대 없으면 시간대 없음 = None 로 표시), 날짜만, 유닉스 초
pub fn parse_dt(s: &str) -> Option<(chrono::DateTime<chrono::Utc>, bool)> {
    let s = s.trim();
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&s.replace(' ', "T")) {
        return Some((t.with_timezone(&chrono::Utc), true));
    }
    let z = s.replace(' ', "T");
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(&z, f) {
            return Some((t.and_utc(), false));
        }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some((d.and_hms_opt(0, 0, 0)?.and_utc(), false));
    }
    if let Ok(f) = s.parse::<f64>() {
        if f.is_finite() {
            // pydantic: 2e10 보다 크면 밀리초로 본다
            let secs = if f.abs() > 2e10 { f / 1000.0 } else { f };
            return Some((crate::util::ts_from_epoch(secs), true));
        }
    }
    None
}

impl Ctx {
    pub fn q_dt(&self, k: &str) -> ApiResult<Option<chrono::DateTime<chrono::Utc>>> {
        match self.q(k) {
            None => Ok(None),
            Some(v) => parse_dt(&v).map(|x| Some(x.0)).ok_or_else(|| ApiError::unprocessable(&format!("{k}: invalid datetime"))),
        }
    }
    pub fn q_float_req(&self, k: &str, ge: f64, le: f64) -> ApiResult<f64> {
        let v = self.q_float_opt(k)?.ok_or_else(|| ApiError::unprocessable(&format!("{k}: field required")))?;
        if v < ge || v > le {
            return Err(ApiError::unprocessable(&format!("{k}: out of range")));
        }
        Ok(v)
    }
}

#[cfg(test)]
mod client_ip_tests {
    use super::*;

    fn ip(allow: &str, peer: &str, xff: Option<&str>) -> Option<String> {
        client_ip_with(allow, Some(peer.to_string()), xff)
    }

    #[test]
    fn cidr_matching() {
        assert!(ip_matches("172.16.0.0/12", "172.17.0.1"));
        assert!(ip_matches("172.16.0.0/12", "172.31.255.255"));
        assert!(!ip_matches("172.16.0.0/12", "172.32.0.1"));
        assert!(!ip_matches("172.16.0.0/12", "192.168.0.1"));
        assert!(ip_matches("10.0.0.0/8", "10.1.2.3"));
        assert!(ip_matches("0.0.0.0/0", "8.8.8.8"));
        assert!(ip_matches("127.0.0.1/32", "127.0.0.1"));
        assert!(!ip_matches("127.0.0.1/32", "127.0.0.2"));
        assert!(ip_matches("fd00::/8", "fd12:3456::1"));
        assert!(!ip_matches("fd00::/8", "fe80::1"));
        // 잘못된 규칙·주소·버전 불일치는 맞지 않는다
        for (r, a) in [("172.16.0.0/33", "172.16.0.1"), ("abc/8", "10.0.0.1"), ("10.0.0.0/x", "10.0.0.1"), ("10.0.0.0/8", "fd00::1"), ("10.0.0.0/8", "nope"), ("", "10.0.0.1")] {
            assert!(!ip_matches(r, a), "{r} {a}");
        }
        assert!(ip_matches("*", "1.2.3.4"));
        assert!(ip_matches("1.2.3.4", "1.2.3.4"));
    }

    #[test]
    fn untrusted_peer_ignores_forwarded_header() {
        // 믿지 않는 곳에서 온 요청이 X-Forwarded-For 로 IP 를 속일 수 없다
        assert_eq!(ip("127.0.0.1", "203.0.113.9", Some("1.1.1.1")), Some("203.0.113.9".into()));
        assert_eq!(ip("172.16.0.0/12", "203.0.113.9", Some("1.1.1.1")), Some("203.0.113.9".into()));
    }

    #[test]
    fn docker_bridge_peer_uses_forwarded_client() {
        // compose 가 127.0.0.1:8091 로 열고 호스트의 tailscale serve 가 접속하면 컨테이너가 보는 peer 는 브리지 게이트웨이다
        assert_eq!(ip("127.0.0.1", "172.18.0.1", Some("100.64.0.5")), Some("172.18.0.1".into()), "목록이 기본값이면 게이트웨이 IP 로 뭉친다");
        assert_eq!(ip("127.0.0.1,172.16.0.0/12", "172.18.0.1", Some("100.64.0.5")), Some("100.64.0.5".into()));
        // 두 기기는 서로 다른 IP 로 보인다
        assert_ne!(ip("172.16.0.0/12", "172.18.0.1", Some("100.64.0.5")), ip("172.16.0.0/12", "172.18.0.1", Some("100.64.0.6")));
    }

    #[test]
    fn forwarded_chain_takes_rightmost_untrusted_hop() {
        // 클라이언트가 앞에 가짜 IP 를 넣어도 믿는 프록시가 붙인 오른쪽 값을 쓴다
        assert_eq!(ip("172.16.0.0/12", "172.18.0.1", Some("6.6.6.6, 100.64.0.5")), Some("100.64.0.5".into()));
        assert_eq!(ip("172.16.0.0/12", "172.18.0.1", Some("100.64.0.5, 172.20.0.3")), Some("100.64.0.5".into()));
        // 전부 믿는 주소면 첫 값, 헤더가 없거나 비면 peer
        assert_eq!(ip("172.16.0.0/12", "172.18.0.1", Some("172.19.0.1")), Some("172.19.0.1".into()));
        assert_eq!(ip("172.16.0.0/12", "172.18.0.1", None), Some("172.18.0.1".into()));
        assert_eq!(ip("172.16.0.0/12", "172.18.0.1", Some(" , ")), Some("172.18.0.1".into()));
        assert_eq!(client_ip_with("*", None, Some("1.1.1.1")), None);
    }

    #[test]
    fn malformed_forwarded_values_are_ignored() {
        let a = "172.16.0.0/12";
        // 믿는 peer 가 보낸 깨진 값은 쓰지 않고 peer 로 돌아간다
        assert_eq!(ip(a, "172.18.0.1", Some("not-an-ip")), Some("172.18.0.1".into()));
        assert_eq!(ip(a, "172.18.0.1", Some("<script>, 999.1.1.1")), Some("172.18.0.1".into()));
        // 깨진 값이 섞여 있어도 올바른 값 중 오른쪽의 믿지 않는 값을 쓴다
        assert_eq!(ip(a, "172.18.0.1", Some("100.64.0.5, garbage")), Some("100.64.0.5".into()));
        assert_eq!(ip(a, "172.18.0.1", Some("garbage, 100.64.0.5")), Some("100.64.0.5".into()));
        // IPv6 클라이언트
        assert_eq!(ip(a, "172.18.0.1", Some("fd7a:115c:a1e0::1")), Some("fd7a:115c:a1e0::1".into()));
        // 아주 긴 헤더도 글자 그대로 저장되지 않는다
        assert_eq!(ip(a, "172.18.0.1", Some(&"x".repeat(5000))), Some("172.18.0.1".into()));
        // 믿지 않는 peer 는 헤더가 올바른 IP 여도 무시
        assert_eq!(ip(a, "203.0.113.9", Some("1.1.1.1")), Some("203.0.113.9".into()));
    }

    #[test]
    fn cidr_boundaries() {
        // /12 경계: 172.16.0.0 ~ 172.31.255.255
        assert!(ip_matches("172.16.0.0/12", "172.16.0.0"));
        assert!(!ip_matches("172.16.0.0/12", "172.15.255.255"));
        assert!(ip_matches("172.16.0.0/12", "172.31.255.255"));
        assert!(!ip_matches("172.16.0.0/12", "172.32.0.0"));
        // /32 와 /0
        assert!(ip_matches("203.0.113.9/32", "203.0.113.9"));
        assert!(!ip_matches("203.0.113.9/32", "203.0.113.10"));
        assert!(ip_matches("0.0.0.0/0", "255.255.255.255"));
    }
}
