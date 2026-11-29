//! Synology DSM 웹 API 클라이언트 (예전 app/dsm.py, dsm_client.py).
//!
//! - 로그인: POST {base}/webapi/entry.cgi api=SYNO.API.Auth version=6 method=login session=FileStation format=sid
//! - 이후 호출: 같은 주소로 POST, sid 는 요청 본문의 `_sid` 로 보낸다 (주소/로그에 남지 않게).
//! - 폴더 판정: SYNO.FileStation.List v2 list (folder_path, limit=1).
//! 모르는 오류 번호는 판정하지 못한 것으로 보고 Unavailable 로 알린다 (fail closed).
use serde_json::json;
use std::time::Duration;

use serde_json::{Map, Value as J};

#[derive(Debug, Clone, PartialEq)]
pub enum DsmError {
    InvalidCredentials,
    SecondFactorRequired,
    Unavailable(String),
    SessionExpired,
    PermissionDenied,
}

impl std::fmt::Display for DsmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DsmError::InvalidCredentials => write!(f, "DsmInvalidCredentials"),
            DsmError::SecondFactorRequired => write!(f, "DsmSecondFactorRequired"),
            DsmError::Unavailable(m) => write!(f, "DsmUnavailable({m})"),
            DsmError::SessionExpired => write!(f, "DsmSessionExpired"),
            DsmError::PermissionDenied => write!(f, "DsmPermissionDenied"),
        }
    }
}
impl std::error::Error for DsmError {}

impl DsmError {
    pub fn kind_name(&self) -> &'static str {
        match self {
            DsmError::InvalidCredentials => "DsmInvalidCredentials",
            DsmError::SecondFactorRequired => "DsmSecondFactorRequired",
            DsmError::Unavailable(_) => "DsmUnavailable",
            DsmError::SessionExpired => "DsmSessionExpired",
            DsmError::PermissionDenied => "DsmPermissionDenied",
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct DsmCredentials {
    pub sid: String,
    pub synotoken: Option<String>,
}
impl std::fmt::Debug for DsmCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DsmCredentials(***)")
    }
}

#[derive(Debug, Clone)]
pub struct DsmLogin {
    pub account: String,
    pub credentials: DsmCredentials,
    pub is_admin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderAccess {
    Allowed,
    Denied,
    SessionExpired,
}

const AUTH_API_VERSION: &str = "6";
const SESSION_NAME: &str = "FileStation";
const MAX_RESPONSE_BYTES: usize = 8_000_000;
const LOGIN_REJECTED: [i64; 5] = [400, 401, 402, 404, 406];
const SECOND_FACTOR_REQUIRED: i64 = 403;
const SESSION_INVALID: [i64; 3] = [106, 107, 119];
const FOLDER_DENIED: [i64; 3] = [105, 407, 408];
/// 삭제 거부: 권한 없음(105, 407), 지우지 못함(900 = 권한·잠금)
const DELETE_DENIED: [i64; 3] = [105, 407, 900];
const UPLOAD_DENIED: [i64; 9] = [105, 407, 408, 414, 1100, 1101, 1102, 1103, 1104];

fn error_code(r: &J) -> Option<i64> {
    match r.get("error").and_then(|e| e.get("code")) {
        Some(J::Number(n)) => n.as_i64(),
        _ => None,
    }
}

#[derive(Clone)]
pub enum DsmClient {
    /// DSM_BASE_URL 이 없으면: 로그인 불가, 폴더 접근은 모두 거부 (fail closed)
    Unverified,
    Http(HttpDsm),
    /// AUTH_MODE=local|hybrid: 앱이 계정을 직접 관리한다 (localauth.rs).
    /// hybrid 이면 DSM 도 함께 있다: 시놀로지 계정 로그인과 시놀로지 폴더 권한 확인에 쓴다.
    Local(crate::localauth::LocalAuth, Option<HttpDsm>),
}

#[derive(Clone)]
pub struct HttpDsm {
    url: String,
    timeout: Duration,
    client: reqwest::Client,
}

pub fn create_client(settings: &crate::config::Settings, pool: &deadpool_postgres::Pool) -> DsmClient {
    let http = if settings.auth_dsm && !settings.dsm_base_url.is_empty() {
        if settings.dsm_base_url.starts_with("http://") {
            tracing::info!("DSM address uses plain HTTP; keep it on the same machine or a trusted network");
        }
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(!settings.dsm_verify_tls)
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .expect("http client");
        Some(HttpDsm {
            url: settings.dsm_base_url.trim_end_matches('/').to_string() + "/webapi/entry.cgi",
            timeout: Duration::from_secs_f64(settings.dsm_timeout_seconds.max(0.1)),
            client,
        })
    } else {
        None
    };
    if settings.auth_local {
        return DsmClient::Local(crate::localauth::LocalAuth { pool: pool.clone(), sources: settings.sources.clone() }, http);
    }
    match http {
        Some(h) => DsmClient::Http(h),
        None => DsmClient::Unverified,
    }
}

/// 로그인 화면이 고른 계정 종류 (0.76.0). 없으면 앱 계정 먼저, 없으면 시놀로지.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    App,
    Synology,
}

/// 앱 계정으로 로그인한 세션인가 (sid 가 "local:<계정>")
pub fn is_local_sid(c: &DsmCredentials) -> bool {
    c.sid.starts_with(crate::localauth::SID_PREFIX)
}

impl HttpDsm {
    async fn call(&self, form: &[(&str, &str)]) -> Result<J, DsmError> {
        let resp = self
            .client
            .post(&self.url)
            .timeout(self.timeout)
            .form(form)
            .send()
            .await
            .map_err(|e| DsmError::Unavailable(if e.is_timeout() { "TimeoutError".into() } else { "URLError".into() }))?;
        let status = resp.status().as_u16();
        let body = read_limited(resp, MAX_RESPONSE_BYTES).await.map_err(|_| DsmError::Unavailable("read".into()))?;
        if status != 200 {
            return Err(DsmError::Unavailable(format!("http {status}")));
        }
        let data: J = serde_json::from_slice(&body).map_err(|_| DsmError::Unavailable("invalid response".into()))?;
        if !data.is_object() {
            return Err(DsmError::Unavailable("invalid response".into()));
        }
        Ok(data)
    }
}

async fn read_limited(resp: reqwest::Response, max: usize) -> Result<Vec<u8>, reqwest::Error> {
    use futures::StreamExt;
    let mut out = Vec::new();
    let mut s = resp.bytes_stream();
    while let Some(chunk) = s.next().await {
        let c = chunk?;
        let take = (max - out.len()).min(c.len());
        out.extend_from_slice(&c[..take]);
        if out.len() >= max {
            break;
        }
    }
    Ok(out)
}

fn success(r: &J) -> bool {
    r.get("success") == Some(&J::Bool(true))
}

impl DsmClient {
    /// 로그인 없이 DSM 이 응답하는지만 본다 (로그인 화면의 "연결 확인").
    pub async fn ping(&self) -> Result<(), String> {
        let h = match self {
            DsmClient::Unverified => return Err("DSM_BASE_URL 이 비어 있음".into()),
            DsmClient::Local(_, None) => return Ok(()),
            DsmClient::Local(_, Some(h)) => h,
            DsmClient::Http(h) => h,
        };
        let r = h
            .call(&[("api", "SYNO.API.Info"), ("version", "1"), ("method", "query"), ("query", "SYNO.API.Auth")])
            .await
            .map_err(|e| format!("{e:?}"))?;
        if success(&r) {
            Ok(())
        } else {
            Err(format!("DSM 응답 오류 {:?}", error_code(&r)))
        }
    }

    /// DSM 에 실제로 물을 수 있는가 (시놀로지 방식, 또는 hybrid)
    pub fn is_http(&self) -> bool {
        matches!(self, DsmClient::Http(_) | DsmClient::Local(_, Some(_)))
    }

    pub fn local(&self) -> Option<&crate::localauth::LocalAuth> {
        match self {
            DsmClient::Local(l, _) => Some(l),
            _ => None,
        }
    }

    /// 이 세션이 DSM 세션일 때 물을 DSM. 앱 계정 세션이면 None.
    fn http_for(&self, c: &DsmCredentials) -> Option<&HttpDsm> {
        match self {
            DsmClient::Http(h) => Some(h),
            DsmClient::Local(_, Some(h)) if !is_local_sid(c) => Some(h),
            _ => None,
        }
    }

    /// 이 세션이 앱 계정 세션일 때의 (계정 관리, 계정 이름)
    fn local_for<'a>(&'a self, c: &'a DsmCredentials) -> Option<(&'a crate::localauth::LocalAuth, &'a str)> {
        match self {
            DsmClient::Local(l, _) => c.sid.strip_prefix(crate::localauth::SID_PREFIX).map(|a| (l, a)),
            _ => None,
        }
    }

    /// 시놀로지 계정 로그인을 받을 수 있는가 (DSM 주소가 있고 단독 실행이 아닐 때)
    pub fn synology_login(&self) -> bool {
        self.is_http()
    }

    pub async fn login(&self, account: &str, password: &str, otp: Option<&str>, provider: Option<Provider>) -> Result<DsmLogin, DsmError> {
        let h = match self {
            // 앱 계정을 골랐는데 앱 계정을 쓰지 않는 설치
            DsmClient::Unverified | DsmClient::Http(_) if provider == Some(Provider::App) => return Err(DsmError::InvalidCredentials),
            DsmClient::Unverified => {
                return Err(DsmError::Unavailable("DSM client is not configured (Phase 0 verification pending)".into()))
            }
            DsmClient::Local(l, http) => {
                use crate::localauth::LocalLogin;
                if provider == Some(Provider::Synology) {
                    // 같은 아이디의 앱 계정이 있으면 시놀로지 계정으로는 받지 않는다 (두 사람이 한 계정으로 합쳐지지 않게)
                    match (l.exists(account).await, http) {
                        (Ok(false), Some(h)) => return h.login(account, password, otp).await,
                        (Ok(_), _) => return Err(DsmError::InvalidCredentials),
                        (Err(e), _) => return Err(DsmError::Unavailable(format!("local login: {e}"))),
                    }
                }
                // 앱 계정이 있으면 그 비밀번호만 본다 (같은 아이디의 시놀로지 계정으로 넘어가지 않는다: 두 사람이 한 계정으로 합쳐지지 않게)
                match l.login(account, password).await {
                    Ok(LocalLogin::Ok(u)) => {
                        return Ok(DsmLogin {
                            credentials: DsmCredentials { sid: format!("{}{}", crate::localauth::SID_PREFIX, u.account), synotoken: None },
                            account: u.account,
                            is_admin: u.is_admin,
                        })
                    }
                    Ok(LocalLogin::Wrong) => return Err(DsmError::InvalidCredentials),
                    Err(e) => return Err(DsmError::Unavailable(format!("local login: {e}"))),
                    Ok(LocalLogin::NoAccount) => match http {
                        Some(h) if provider != Some(Provider::App) => h,
                        _ => return Err(DsmError::InvalidCredentials),
                    },
                }
            }
            DsmClient::Http(h) => h,
        };
        h.login(account, password, otp).await
    }
}

impl HttpDsm {
    async fn login(&self, account: &str, password: &str, otp: Option<&str>) -> Result<DsmLogin, DsmError> {
        let h = self;
        let mut form = vec![
            ("api", "SYNO.API.Auth"),
            ("version", AUTH_API_VERSION),
            ("method", "login"),
            ("account", account),
            ("passwd", password),
            ("session", SESSION_NAME),
            ("format", "sid"),
        ];
        if let Some(o) = otp.filter(|o| !o.is_empty()) {
            form.push(("otp_code", o));
        }
        let r = h.call(&form).await?;
        if success(&r) {
            let sid = r.get("data").and_then(|d| d.get("sid")).and_then(|s| s.as_str()).unwrap_or("");
            if sid.is_empty() {
                return Err(DsmError::Unavailable("login response without a session".into()));
            }
            return Ok(DsmLogin {
                account: account.to_string(),
                credentials: DsmCredentials { sid: sid.to_string(), synotoken: None },
                is_admin: false,
            });
        }
        let code = error_code(&r);
        if code == Some(SECOND_FACTOR_REQUIRED) {
            return Err(DsmError::SecondFactorRequired);
        }
        if code.map(|c| LOGIN_REJECTED.contains(&c)).unwrap_or(false) {
            return Err(DsmError::InvalidCredentials);
        }
        Err(DsmError::Unavailable(format!("login error {}", code.map(|c| c.to_string()).unwrap_or("None".into()))))
    }
}

impl DsmClient {

    pub async fn fetch_is_admin(&self, c: &DsmCredentials) -> bool {
        if let Some((l, account)) = self.local_for(c) {
            return l.is_admin(account).await;
        }
        let Some(h) = self.http_for(c) else { return false };
        let Ok(r) = h.call(&[("api", "SYNO.Core.Desktop.Initdata"), ("version", "1"), ("method", "get"), ("_sid", &c.sid)]).await
        else {
            return false;
        };
        success(&r) && r.get("data").and_then(|d| d.get("Session")).and_then(|s| s.get("is_admin")) == Some(&J::Bool(true))
    }

    pub async fn fetch_uid(&self, c: &DsmCredentials) -> Option<i64> {
        if let Some((l, account)) = self.local_for(c) {
            // 앱 계정 번호는 음수로 돌려준다: 시놀로지 uid(0 이상)와 절대 겹치지 않는다
            return l.uid(account).await.map(|u| -u);
        }
        let Some(h) = self.http_for(c) else { return None };
        let r = h.call(&[("api", "SYNO.FileStation.Info"), ("version", "2"), ("method", "get"), ("_sid", &c.sid)]).await.ok()?;
        if !success(&r) {
            return None;
        }
        let uid = r.get("data")?.get("uid")?;
        match uid {
            J::Number(n) => n.as_i64().filter(|v| *v >= 0),
            _ => None,
        }
    }

    pub async fn probe_identity(&self, c: &DsmCredentials) -> J {
        let Some(h) = self.http_for(c) else { return J::Object(Map::new()) };
        let mut out = Map::new();
        for (name, api, ver) in [
            ("initdata", "SYNO.Core.Desktop.Initdata", "1"),
            ("filestation_info", "SYNO.FileStation.Info", "2"),
            ("normal_user", "SYNO.Core.NormalUser", "1"),
        ] {
            let r = match h.call(&[("api", api), ("version", ver), ("method", "get"), ("_sid", &c.sid)]).await {
                Ok(r) => r,
                Err(e) => {
                    out.insert(name.into(), serde_json::json!({"error": e.kind_name()}));
                    continue;
                }
            };
            if !success(&r) {
                out.insert(name.into(), serde_json::json!({"error_code": error_code(&r)}));
                continue;
            }
            let data = r.get("data").cloned().unwrap_or(J::Null);
            let mut ent = Map::new();
            match &data {
                J::Object(o) => {
                    let mut keys: Vec<String> = o.keys().cloned().collect();
                    keys.sort();
                    keys.truncate(40);
                    ent.insert("keys".into(), J::from(keys));
                }
                other => {
                    ent.insert("keys".into(), J::from(py_type_name(other)));
                }
            }
            let mut idlike = Map::new();
            fn walk(o: &J, path: &str, depth: usize, idlike: &mut Map<String, J>) {
                if depth > 2 {
                    return;
                }
                let J::Object(m) = o else { return };
                for (k, v) in m {
                    if v.is_object() {
                        walk(v, &format!("{path}{k}."), depth + 1, idlike);
                    } else if ["uid", "userid", "user_id", "gid", "id", "user_uid"].contains(&k.to_lowercase().as_str())
                        && (v.is_i64() || v.is_u64() || v.is_string())
                    {
                        let s = match v {
                            J::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        if s.chars().count() <= 12 {
                            idlike.insert(format!("{path}{k}"), v.clone());
                        }
                    }
                }
            }
            walk(&data, "", 0, &mut idlike);
            if let Some(J::Object(sess)) = data.get("Session") {
                let mut keys: Vec<String> = sess.keys().cloned().collect();
                keys.sort();
                keys.truncate(40);
                ent.insert("session_keys".into(), J::from(keys));
            }
            ent.insert("idlike".into(), J::Object(idlike));
            let has_mail = data.as_object().map(|o| o.keys().any(|k| k.to_lowercase().contains("mail"))).unwrap_or(false);
            ent.insert("has_email_field".into(), J::Bool(has_mail));
            out.insert(name.into(), J::Object(ent));
        }
        J::Object(out)
    }

    pub async fn logout(&self, c: &DsmCredentials) -> Result<(), DsmError> {
        let Some(h) = self.http_for(c) else { return Ok(()) };
        h.call(&[
            ("api", "SYNO.API.Auth"),
            ("version", AUTH_API_VERSION),
            ("method", "logout"),
            ("session", SESSION_NAME),
            ("_sid", &c.sid),
        ])
        .await?;
        Ok(())
    }

    /// 세션이 살아 있으면 true, 만료면 false, 판정하지 못하면 Err
    pub async fn keepalive(&self, c: &DsmCredentials) -> Result<bool, DsmError> {
        let Some(h) = self.http_for(c) else { return Ok(true) };
        let r = h
            .call(&[
                ("api", "SYNO.FileStation.List"),
                ("version", "2"),
                ("method", "list_share"),
                ("offset", "0"),
                ("limit", "1"),
                ("_sid", &c.sid),
            ])
            .await?;
        if success(&r) {
            return Ok(true);
        }
        let code = error_code(&r);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            tracing::info!("dsm session ended by DSM (keepalive, error {})", code.unwrap());
            return Ok(false);
        }
        Err(DsmError::Unavailable(format!("keepalive error {code:?}")))
    }

    pub async fn check_folder(&self, c: &DsmCredentials, dsm_path: &str) -> Result<FolderAccess, DsmError> {
        // 앱 전용 폴더: 누가 볼 수 있는지는 소스 종류가 이미 정했다 (authz.rs 후보 규칙). DSM 에 묻지 않는다.
        if dsm_path.starts_with(crate::config::LIB_PREFIX) {
            return Ok(if self.local().is_some() { FolderAccess::Allowed } else { FolderAccess::Denied });
        }
        // 시놀로지 폴더: 시놀로지 계정으로 로그인한 세션만, DSM 권한대로
        let Some(h) = self.http_for(c) else { return Ok(FolderAccess::Denied) };
        if !dsm_path.starts_with('/') || dsm_path.contains('\0') || format!("{dsm_path}/").contains("/../") || dsm_path.len() > 1024 {
            return Ok(FolderAccess::Denied);
        }
        let r = h
            .call(&[
                ("api", "SYNO.FileStation.List"),
                ("version", "2"),
                ("method", "list"),
                ("folder_path", dsm_path),
                ("offset", "0"),
                ("limit", "1"),
                ("_sid", &c.sid),
            ])
            .await?;
        if success(&r) {
            return Ok(FolderAccess::Allowed);
        }
        let code = error_code(&r);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            tracing::info!("dsm session ended by DSM (folder check, error {})", code.unwrap());
            return Ok(FolderAccess::SessionExpired);
        }
        if code.map(|c| FOLDER_DENIED.contains(&c)).unwrap_or(false) {
            return Ok(FolderAccess::Denied);
        }
        Err(DsmError::Unavailable(format!("folder check error {code:?}")))
    }

    /// 이 폴더에 올릴(쓸) 수 있는가. 확실할 때만 Some: 공유 폴더는 DSM 이 알려 주는 내 권한(share_right: RW/RO/NA),
    /// 그 아래 폴더는 ACL 방식일 때의 쓰기 권한. 모르면 None (화면은 막지 않고 올릴 때 DSM 이 판정한다).
    /// 두 번째 값은 판단에 쓴 DSM 응답의 해당 항목(진단용).
    pub async fn write_info(&self, c: &DsmCredentials, account: &str, dsm_path: &str) -> (Option<bool>, J) {
        if dsm_path.starts_with(crate::config::LIB_PREFIX) {
            let Some(l) = self.local() else { return (None, J::Null) };
            let Some(dir) = l.real_dir(account, dsm_path) else { return (Some(false), json!({"local": "not your folder"})) };
            let Ok(p) = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()) else { return (None, J::Null) };
            let ok = unsafe { libc::access(p.as_ptr(), libc::W_OK) == 0 };
            return (Some(ok), json!({"local": dir.display().to_string(), "writable": ok}));
        }
        let Some(h) = self.http_for(c) else { return (Some(false), json!({"dsm": "no synology session"})) };
        let p = dsm_path.trim_end_matches('/');
        if !p.starts_with('/') || p.contains('\0') || format!("{p}/").contains("/../") || p.len() > 1024 || p.len() < 2 {
            return (Some(false), J::Null);
        }
        let (parent, name) = match p.rfind('/') {
            Some(0) => ("", &p[1..]),
            Some(i) => (&p[..i], &p[i + 1..]),
            None => return (None, J::Null),
        };
        let share = parent.is_empty();
        // 읽기 전용 공유 폴더 안은 어디나 읽기 전용이다 (내 홈 폴더 /home 은 공유 폴더 목록에 없어 건너뛴다)
        if !share {
            let top = p.split('/').nth(1).unwrap_or("");
            if top != "home" {
                let (sr, _) = Box::pin(self.write_info(c, account, &format!("/{top}"))).await;
                if sr == Some(false) {
                    return (Some(false), json!({"share_read_only": top}));
                }
            }
        }
        let mut form = vec![("api", "SYNO.FileStation.List"), ("version", "2"), ("additional", "[\"perm\"]"), ("offset", "0"), ("limit", "1000"), ("_sid", &c.sid)];
        if share {
            form.push(("method", "list_share"));
        } else {
            form.extend([("method", "list"), ("folder_path", parent), ("filetype", "dir")]);
        }
        let Ok(r) = h.call(&form).await else { return (None, json!({"error": "request failed"})) };
        if !success(&r) {
            return (None, json!({"error_code": error_code(&r)}));
        }
        let key = if share { "shares" } else { "files" };
        let item = r.get("data").and_then(|d| d.get(key)).and_then(|f| f.as_array()).and_then(|a| a.iter().find(|f| f.get("name").and_then(|n| n.as_str()) == Some(name))).cloned();
        match item {
            Some(it) => (right_from_item(&it, share), it),
            None => (None, json!({"not_in_listing": name})),
        }
    }

    /// 이 폴더 바로 아래 폴더들의 쓰기 권한 (이름 → 쓸 수 있음). DSM 이 확실히 알려 준 것만 담는다 (ACL 방식 폴더).
    pub async fn children_write(&self, c: &DsmCredentials, dsm_path: &str) -> std::collections::HashMap<String, bool> {
        let mut out = std::collections::HashMap::new();
        if dsm_path.starts_with(crate::config::LIB_PREFIX) {
            return out;
        }
        let Some(h) = self.http_for(c) else { return out };
        if !dsm_path.starts_with('/') || dsm_path.contains('\0') || format!("{dsm_path}/").contains("/../") || dsm_path.len() > 1024 {
            return out;
        }
        let Ok(r) = h
            .call(&[
                ("api", "SYNO.FileStation.List"),
                ("version", "2"),
                ("method", "list"),
                ("folder_path", dsm_path),
                ("filetype", "dir"),
                ("additional", "[\"perm\"]"),
                ("offset", "0"),
                ("limit", "1000"),
                ("_sid", &c.sid),
            ])
            .await
        else {
            return out;
        };
        if !success(&r) {
            return out;
        }
        for f in r.get("data").and_then(|d| d.get("files")).and_then(|f| f.as_array()).into_iter().flatten() {
            let name = f.get("name").and_then(|n| n.as_str()).unwrap_or("");
            if let (false, Some(w)) = (name.is_empty(), right_from_item(f, false)) {
                out.insert(name.to_string(), w);
            }
        }
        out
    }

    /// DSM 의 쓰기 권한 확인(CheckPermission) 응답 그대로. 성공 답은 믿지 않는다 (삭제 확인은 권한 오류 거절만 쓴다).
    pub async fn check_permission_raw(&self, c: &DsmCredentials, dsm_path: &str) -> J {
        let Some(h) = self.http_for(c) else { return J::Null };
        if !dsm_path.starts_with('/') || dsm_path.contains('\0') || format!("{dsm_path}/").contains("/../") {
            return J::Null;
        }
        h.call(&[
            ("api", "SYNO.FileStation.CheckPermission"),
            ("version", "3"),
            ("method", "write"),
            ("path", dsm_path),
            ("filename", ".photos-write-check.jpg"),
            ("overwrite", "true"),
            ("create_only", "true"),
            ("_sid", &c.sid),
        ])
        .await
        .map(|r| json!({"success": success(&r), "error": r.get("error")}))
        .unwrap_or_else(|_| json!({"error": "request failed"}))
    }

    /// File Station 업로드. 같은 이름이 있으면 Ok(false), 올렸으면 Ok(true).
    pub async fn upload(
        &self,
        c: &DsmCredentials,
        account: &str,
        dest_dir: &str,
        filename: &str,
        file_path: &std::path::Path,
        size: u64,
        content_type: &str,
        mtime_ms: Option<i64>,
    ) -> Result<bool, DsmError> {
        // 앱 전용 폴더로 올리기: DSM 을 거치지 않고 직접 쓴다 (시놀로지 계정도 앱 전용 폴더에는 이렇게 올린다)
        if dest_dir.starts_with(crate::config::LIB_PREFIX) {
            let _ = (size, content_type);
            let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
            if filename.is_empty() || filename.contains('/') || filename.contains('\0') || filename.starts_with('.') {
                return Err(DsmError::PermissionDenied);
            }
            let Some(dir) = l.real_dir(account, dest_dir) else { return Err(DsmError::PermissionDenied) };
            let (name, from) = (filename.to_string(), file_path.to_path_buf());
            let r = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
                let placed = crate::localauth::place_file(&dir, &name, &from)?;
                // 0.82.0: 옮기기에서 부를 때는 원본의 수정 시각을 그대로 둔다 (날짜 없는 사진의 시각이 바뀌지 않게)
                if let (true, Some(ms)) = (placed, mtime_ms) {
                    if let Ok(f) = std::fs::OpenOptions::new().append(true).open(dir.join(&name)) {
                        let _ = f.set_modified(std::time::UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64));
                    }
                }
                Ok(placed)
            })
                .await
                .map_err(|_| DsmError::Unavailable("join".into()))?;
            return match r {
                Ok(v) => Ok(v),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => {
                    Err(DsmError::PermissionDenied)
                }
                Err(e) => Err(DsmError::Unavailable(format!("write: {}", e.kind()))),
            };
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        if !dest_dir.starts_with('/')
            || dest_dir.contains('\0')
            || format!("{dest_dir}/").contains("/../")
            || dest_dir.len() > 1024
            || filename.is_empty()
            || filename.contains('/')
            || filename.contains('\0')
        {
            return Err(DsmError::PermissionDenied);
        }
        let file = tokio::fs::File::open(file_path).await.map_err(|_| DsmError::Unavailable("OSError".into()))?;
        let stream = tokio_util::io::ReaderStream::with_capacity(file, 1 << 20);
        let body = reqwest::Body::wrap_stream(stream);
        let ctype = if content_type.is_empty() { "application/octet-stream" } else { content_type };
        let safe_name = filename.replace('\\', "\\\\").replace('"', "%22").replace(['\r', '\n'], "");
        let part = reqwest::multipart::Part::stream_with_length(body, size)
            .file_name(safe_name)
            .mime_str(ctype)
            .map_err(|_| DsmError::Unavailable("mime".into()))?;
        let mut form = reqwest::multipart::Form::new().text("path", dest_dir.to_string()).text("create_parents", "true").text("overwrite", "false");
        if let Some(ms) = mtime_ms {
            form = form.text("mtime", ms.to_string());
        }
        let form = form.part("file", part);
        let timeout = h.timeout.as_secs_f64().max(600.0).max(size as f64 / 200_000.0);
        let resp = h
            .client
            .post(&h.url)
            .query(&[("api", "SYNO.FileStation.Upload"), ("version", "2"), ("method", "upload"), ("_sid", &c.sid)])
            .multipart(form)
            .timeout(Duration::from_secs_f64(timeout))
            .send()
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        let status = resp.status().as_u16();
        let body = read_limited(resp, MAX_RESPONSE_BYTES).await.map_err(|_| DsmError::Unavailable("read".into()))?;
        if status != 200 {
            return Err(DsmError::Unavailable(format!("http {status}")));
        }
        let data: J = serde_json::from_slice(&body).map_err(|_| DsmError::Unavailable("invalid response".into()))?;
        if success(&data) {
            let skip = data.get("data").and_then(|d| d.get("blSkip")) == Some(&J::Bool(true));
            return Ok(!skip);
        }
        let code = error_code(&data);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            return Err(DsmError::SessionExpired);
        }
        if code.map(|c| UPLOAD_DENIED.contains(&c)).unwrap_or(false) {
            return Err(DsmError::PermissionDenied);
        }
        Err(DsmError::Unavailable(format!("upload error {code:?}")))
    }

    /// 0.80.0: 파일 삭제. 앱 폴더(/@lib/)는 내 폴더의 #recycle 로 옮긴다(색인하지 않는 폴더, 직접 비우거나 되살린다).
    /// 시놀로지 폴더는 내 DSM 세션으로 File Station 삭제를 부른다(그 공유 폴더에 휴지통이 켜져 있으면 DSM 이 휴지통으로 옮긴다).
    /// 경로 하나하나의 결과를 돌려준다: Ok(()) 지움, Err(PermissionDenied) 권한 없음, 그 밖은 실패.
    pub async fn delete_file(&self, c: &DsmCredentials, account: &str, path: &str, expect_size: i64) -> Result<(), DsmError> {
        let p = path.trim_end_matches('/');
        if !p.starts_with('/') || p.contains('\0') || format!("{p}/").contains("/../") || p.len() > 2048 {
            return Err(DsmError::PermissionDenied);
        }
        let Some(i) = p.rfind('/').filter(|i| *i > 0) else { return Err(DsmError::PermissionDenied) };
        let (parent, name) = (&p[..i], &p[i + 1..]);
        // 이름 하나짜리 파일만: 숨김·와일드카드·빈 이름·폴더 경로 모양은 거절
        if name.is_empty() || name.starts_with('.') || name.contains(['*', '?', '"']) || p.split('/').skip(1).any(|seg| seg.is_empty() || seg == "." || seg == "..") || expect_size <= 0 {
            return Err(DsmError::PermissionDenied);
        }
        if p.starts_with(crate::config::LIB_PREFIX) {
            let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
            let Some(dir) = l.real_dir(account, parent) else { return Err(DsmError::PermissionDenied) };
            // 내 폴더(라이브러리 개인 폴더의 맨 위) = /@lib/<key>/<계정>
            let rest = &p[crate::config::LIB_PREFIX.len()..];
            let mut it = rest.splitn(3, '/');
            let (key, acct, inner) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
            let Some(home) = l.real_dir(account, &format!("{}{key}/{acct}", crate::config::LIB_PREFIX)) else { return Err(DsmError::PermissionDenied) };
            let (from, to_rel, home) = (dir.join(name), inner.to_string(), home);
            let r = tokio::task::spawn_blocking(move || crate::localauth::to_recycle(&home, &from, &to_rel, expect_size as u64)).await.map_err(|_| DsmError::Unavailable("join".into()))?;
            return match r {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => Err(DsmError::PermissionDenied),
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Err(DsmError::Unavailable("file changed".into())),
                Err(e) => Err(DsmError::Unavailable(format!("move: {}", e.kind()))),
            };
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        let arr = serde_json::to_string(&[p]).unwrap_or_default();
        // 지우기 전에: 그 경로가 폴더가 아닌 파일이고 크기가 색인한 그대로인지 확인한다 (같은 이름의 다른 파일을 지우지 않게)
        let info = h
            .call(&[("api", "SYNO.FileStation.List"), ("version", "2"), ("method", "getinfo"), ("path", &arr), ("additional", "[\"size\"]"), ("_sid", &c.sid)])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        if !success(&info) {
            let code = error_code(&info);
            if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
                return Err(DsmError::SessionExpired);
            }
            return Err(DsmError::Unavailable(format!("getinfo error {code:?}")));
        }
        let f = info.get("data").and_then(|d| d.get("files")).and_then(|f| f.as_array()).and_then(|a| a.first()).cloned().unwrap_or(J::Null);
        if f.get("code").is_some() {
            return Ok(()); // 이미 없다
        }
        let isdir = f.get("isdir").and_then(|v| v.as_bool()).unwrap_or(true);
        let size = f.get("additional").and_then(|a| a.get("size")).and_then(|v| v.as_i64());
        if isdir || f.get("path").and_then(|v| v.as_str()) != Some(p) || size != Some(expect_size) {
            return Err(DsmError::Unavailable("file changed".into()));
        }
        let r = h
            .call(&[("api", "SYNO.FileStation.Delete"), ("version", "2"), ("method", "delete"), ("path", &arr), ("recursive", "false"), ("_sid", &c.sid)])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        if success(&r) {
            return Ok(());
        }
        let code = error_code(&r);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            return Err(DsmError::SessionExpired);
        }
        if code == Some(408) {
            return Ok(()); // 이미 없다
        }
        if code.map(|c| DELETE_DENIED.contains(&c)).unwrap_or(false) {
            return Err(DsmError::PermissionDenied);
        }
        Err(DsmError::Unavailable(format!("delete error {code:?}")))
    }

    /// 0.82.4: 지우기 전 점검 (아무것도 지우지 않는다). 지울 파일마다 "색인한 그 파일 그대로인가"를 본다:
    /// 파일이어야 하고(폴더·링크 아님), 크기가 같고, DSM 이 수정 시각을 알려 주면 색인한 시각과 2초 안으로 같아야 한다.
    /// 하나라도 달라 보이면 Changed, 이미 없으면 Gone. 부르는 쪽이 하나라도 Changed 면 아무것도 지우지 않는다.
    pub async fn verify_files(&self, c: &DsmCredentials, account: &str, files: &[(String, i64, Option<i64>)]) -> Result<Vec<Ident>, DsmError> {
        let mut out = vec![Ident::Changed; files.len()];
        let mut remote: Vec<usize> = Vec::new();
        for (i, (p, size, mt)) in files.iter().enumerate() {
            let p = p.trim_end_matches('/');
            if !path_ok(p) || *size <= 0 {
                continue; // 모양이 이상하면 Changed 로 남긴다
            }
            if p.starts_with(crate::config::LIB_PREFIX) {
                let Some(l) = self.local() else { continue };
                let Some(i2) = p.rfind('/').filter(|i| *i > 0) else { continue };
                let Some(dir) = l.real_dir(account, &p[..i2]) else { continue };
                let (path, size, mt) = (dir.join(&p[i2 + 1..]), *size, *mt);
                let r = tokio::task::spawn_blocking(move || {
                    use std::os::unix::fs::MetadataExt;
                    match std::fs::symlink_metadata(&path) {
                        Ok(m) if m.is_file() => {
                            if m.len() as i64 != size || !mtime_close(Some(m.mtime()), mt) {
                                Ident::Changed
                            } else {
                                Ident::Same
                            }
                        }
                        Ok(_) => Ident::Changed,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ident::Gone,
                        Err(_) => Ident::Changed,
                    }
                })
                .await
                .map_err(|_| DsmError::Unavailable("join".into()))?;
                out[i] = r;
            } else {
                remote.push(i);
            }
        }
        if remote.is_empty() {
            return Ok(out);
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        for chunk in remote.chunks(50) {
            let arr = serde_json::to_string(&chunk.iter().map(|i| files[*i].0.trim_end_matches('/')).collect::<Vec<_>>()).unwrap_or_default();
            let info = h
                .call(&[("api", "SYNO.FileStation.List"), ("version", "2"), ("method", "getinfo"), ("path", &arr), ("additional", "[\"size\",\"time\"]"), ("_sid", &c.sid)])
                .await
                .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
            if !success(&info) {
                let code = error_code(&info);
                if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
                    return Err(DsmError::SessionExpired);
                }
                return Err(DsmError::Unavailable(format!("getinfo error {code:?}")));
            }
            let list = info.get("data").and_then(|d| d.get("files")).and_then(|f| f.as_array()).cloned().unwrap_or_default();
            for i in chunk {
                let (p, size, mt) = (&files[*i].0, files[*i].1, files[*i].2);
                let p = p.trim_end_matches('/');
                // 답에서 그 경로의 항목을 찾는다 (순서를 믿지 않는다). 없으면 Changed 로 남긴다
                let Some(f) = list.iter().find(|f| f.get("path").and_then(|v| v.as_str()) == Some(p)) else { continue };
                if let Some(code) = f.get("code").and_then(|v| v.as_i64()) {
                    if code == 408 {
                        out[*i] = Ident::Gone;
                        continue;
                    }
                    return Err(DsmError::Unavailable(format!("getinfo item error {code}")));
                }
                let isdir = f.get("isdir").and_then(|v| v.as_bool()).unwrap_or(true);
                let got = f.get("additional").and_then(|a| a.get("size")).and_then(|v| v.as_i64());
                let mtime = f.get("additional").and_then(|a| a.get("time")).and_then(|t| t.get("mtime")).and_then(|v| v.as_i64());
                out[*i] = if isdir || got != Some(size) || !mtime_close(mtime, mt) { Ident::Changed } else { Ident::Same };
            }
        }
        Ok(out)
    }

    /// 0.81.0: 새 폴더. 앱 폴더는 직접 만들고(0755), 시놀로지 폴더는 내 DSM 세션으로 File Station CreateFolder.
    pub async fn create_folder(&self, c: &DsmCredentials, account: &str, parent: &str, name: &str) -> Result<(), DsmError> {
        let p = parent.trim_end_matches('/');
        if !p.starts_with('/') || p.contains('\0') || format!("{p}/").contains("/../") || name.contains(['/', '\0']) || name.is_empty() {
            return Err(DsmError::PermissionDenied);
        }
        if p.starts_with(crate::config::LIB_PREFIX) {
            let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
            let Some(dir) = l.real_dir(account, p) else { return Err(DsmError::PermissionDenied) };
            let target = dir.join(name);
            let r = tokio::task::spawn_blocking(move || {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new().mode(0o755).create(&target)
            })
            .await
            .map_err(|_| DsmError::Unavailable("join".into()))?;
            return match r {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(DsmError::Unavailable("exists".into())),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => Err(DsmError::PermissionDenied),
                Err(e) => Err(DsmError::Unavailable(format!("mkdir: {}", e.kind()))),
            };
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        let fp = serde_json::to_string(&[p]).unwrap_or_default();
        let nm = serde_json::to_string(&[name]).unwrap_or_default();
        let r = h
            .call(&[("api", "SYNO.FileStation.CreateFolder"), ("version", "2"), ("method", "create"), ("folder_path", &fp), ("name", &nm), ("force_parent", "false"), ("_sid", &c.sid)])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        if success(&r) {
            return Ok(());
        }
        let code = error_code(&r);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            return Err(DsmError::SessionExpired);
        }
        if code == Some(1101) || code == Some(414) {
            return Err(DsmError::Unavailable("exists".into()));
        }
        if code.map(|c| UPLOAD_DENIED.contains(&c)).unwrap_or(false) {
            return Err(DsmError::PermissionDenied);
        }
        Err(DsmError::Unavailable(format!("create error {code:?}")))
    }

    /// 0.81.0: 폴더 삭제 (부르는 쪽이 안을 미리 확인한다). 앱 폴더는 내 폴더의 #recycle 로 통째로 옮기고,
    /// 시놀로지 폴더는 내 DSM 세션으로 File Station 삭제(하위 포함, 휴지통이 켜져 있으면 휴지통으로).
    pub async fn delete_folder(&self, c: &DsmCredentials, account: &str, path: &str) -> Result<(), DsmError> {
        let p = path.trim_end_matches('/');
        if !p.starts_with('/') || p.contains(['\0', '*', '?']) || p.split('/').skip(1).any(|seg| seg.is_empty() || seg == "." || seg == "..") || p.matches('/').count() < 2 {
            return Err(DsmError::PermissionDenied);
        }
        if p.starts_with(crate::config::LIB_PREFIX) {
            let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
            let Some(dir) = l.real_dir(account, p) else { return Err(DsmError::PermissionDenied) };
            let rest = &p[crate::config::LIB_PREFIX.len()..];
            let mut it = rest.splitn(3, '/');
            let (key, acct, inner) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
            if inner.is_empty() {
                return Err(DsmError::PermissionDenied); // 내 폴더 맨 위는 지우지 않는다
            }
            let Some(home) = l.real_dir(account, &format!("{}{key}/{acct}", crate::config::LIB_PREFIX)) else { return Err(DsmError::PermissionDenied) };
            let inner = inner.to_string();
            let r = tokio::task::spawn_blocking(move || crate::localauth::dir_to_recycle(&home, &dir, &inner)).await.map_err(|_| DsmError::Unavailable("join".into()))?;
            return match r {
                Ok(()) => Ok(()),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => Err(DsmError::PermissionDenied),
                Err(e) => Err(DsmError::Unavailable(format!("move: {}", e.kind()))),
            };
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        let arr = serde_json::to_string(&[p]).unwrap_or_default();
        let info = h
            .call(&[("api", "SYNO.FileStation.List"), ("version", "2"), ("method", "getinfo"), ("path", &arr), ("_sid", &c.sid)])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        let f = info.get("data").and_then(|d| d.get("files")).and_then(|f| f.as_array()).and_then(|a| a.first()).cloned().unwrap_or(J::Null);
        if !success(&info) || f.get("isdir").and_then(|v| v.as_bool()) != Some(true) || f.get("path").and_then(|v| v.as_str()) != Some(p) {
            return Err(DsmError::Unavailable("not a folder".into()));
        }
        let r = h
            .call(&[("api", "SYNO.FileStation.Delete"), ("version", "2"), ("method", "delete"), ("path", &arr), ("recursive", "true"), ("_sid", &c.sid)])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        if success(&r) {
            return Ok(());
        }
        let code = error_code(&r);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            return Err(DsmError::SessionExpired);
        }
        if code.map(|c| DELETE_DENIED.contains(&c)).unwrap_or(false) {
            return Err(DsmError::PermissionDenied);
        }
        Err(DsmError::Unavailable(format!("delete error {code:?}")))
    }

    /// 0.82.0: 경로마다 (폴더인가, 크기) 또는 None(없음). 앱 폴더는 직접(링크를 따라가지 않음), 시놀로지는 File Station getinfo.
    pub async fn stat_paths(&self, c: &DsmCredentials, account: &str, paths: &[String]) -> Result<Vec<Option<(bool, i64)>>, DsmError> {
        let mut out = Vec::new();
        let mut remote: Vec<(usize, String)> = Vec::new();
        for (i, p) in paths.iter().enumerate() {
            out.push(None);
            if !path_ok(p) {
                return Err(DsmError::PermissionDenied);
            }
            if p.starts_with(crate::config::LIB_PREFIX) {
                let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
                let Some(k) = p.rfind('/') else { return Err(DsmError::PermissionDenied) };
                let Some(dir) = l.real_dir(account, &p[..k]) else { return Err(DsmError::PermissionDenied) };
                out[i] = std::fs::symlink_metadata(dir.join(&p[k + 1..])).ok().map(|m| (m.is_dir(), m.len() as i64));
            } else {
                remote.push((i, p.clone()));
            }
        }
        if remote.is_empty() {
            return Ok(out);
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        for chunk in remote.chunks(100) {
            let arr = serde_json::to_string(&chunk.iter().map(|x| x.1.as_str()).collect::<Vec<_>>()).unwrap_or_default();
            let info = h
                .call(&[("api", "SYNO.FileStation.List"), ("version", "2"), ("method", "getinfo"), ("path", &arr), ("additional", "[\"size\"]"), ("_sid", &c.sid)])
                .await
                .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
            if !success(&info) {
                let code = error_code(&info);
                if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
                    return Err(DsmError::SessionExpired);
                }
                return Err(DsmError::Unavailable(format!("getinfo error {code:?}")));
            }
            let files = info.get("data").and_then(|d| d.get("files")).and_then(|f| f.as_array()).cloned().unwrap_or_default();
            for (i, p) in chunk {
                let f = files.iter().find(|f| f.get("path").and_then(|v| v.as_str()) == Some(p.as_str()));
                out[*i] = f.filter(|f| f.get("code").is_none()).map(|f| {
                    (f.get("isdir").and_then(|v| v.as_bool()).unwrap_or(false), f.get("additional").and_then(|a| a.get("size")).and_then(|v| v.as_i64()).unwrap_or(-1))
                });
            }
        }
        Ok(out)
    }

    /// 0.82.0: 이름 바꾸기 (폴더·파일). 같은 이름이 이미 있으면 바꾸지 않는다(Err "exists").
    /// 앱 폴더는 같은 폴더 안에서 직접 rename (내 폴더 맨 위는 안 됨), 시놀로지는 내 DSM 세션으로 File Station Rename.
    pub async fn rename_path(&self, c: &DsmCredentials, account: &str, path: &str, new_name: &str) -> Result<(), DsmError> {
        let p = path.trim_end_matches('/');
        if !path_ok(p) || p.matches('/').count() < 2 || new_name.is_empty() || new_name.contains(['/', '\0']) || new_name.starts_with('.') {
            return Err(DsmError::PermissionDenied);
        }
        let Some(k) = p.rfind('/') else { return Err(DsmError::PermissionDenied) };
        let (parent, old) = (&p[..k], &p[k + 1..]);
        if p.starts_with(crate::config::LIB_PREFIX) {
            let rest = &p[crate::config::LIB_PREFIX.len()..];
            if rest.splitn(3, '/').nth(2).unwrap_or("").is_empty() {
                return Err(DsmError::PermissionDenied); // 내 폴더 맨 위는 이름을 바꾸지 않는다
            }
            let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
            let Some(dir) = l.real_dir(account, parent) else { return Err(DsmError::PermissionDenied) };
            let (from, to) = (dir.join(old), dir.join(new_name));
            let r = tokio::task::spawn_blocking(move || {
                if std::fs::symlink_metadata(&to).is_ok() {
                    return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
                }
                std::fs::symlink_metadata(&from)?;
                std::fs::rename(&from, &to)
            })
            .await
            .map_err(|_| DsmError::Unavailable("join".into()))?;
            return match r {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(DsmError::Unavailable("exists".into())),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => Err(DsmError::PermissionDenied),
                Err(e) => Err(DsmError::Unavailable(format!("rename: {}", e.kind()))),
            };
        }
        let target = format!("{parent}/{new_name}");
        if self.stat_paths(c, account, &[target]).await?.first().cloned().flatten().is_some() {
            return Err(DsmError::Unavailable("exists".into()));
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        let arr = serde_json::to_string(&[p]).unwrap_or_default();
        let nm = serde_json::to_string(&[new_name]).unwrap_or_default();
        let r = h
            .call(&[("api", "SYNO.FileStation.Rename"), ("version", "2"), ("method", "rename"), ("path", &arr), ("name", &nm), ("_sid", &c.sid)])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        if success(&r) {
            return Ok(());
        }
        let code = error_code(&r);
        if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
            return Err(DsmError::SessionExpired);
        }
        if code == Some(414) || code == Some(1201) {
            return Err(DsmError::Unavailable("exists".into()));
        }
        if code.map(|c| UPLOAD_DENIED.contains(&c) || DELETE_DENIED.contains(&c)).unwrap_or(false) {
            return Err(DsmError::PermissionDenied);
        }
        Err(DsmError::Unavailable(format!("rename error {code:?}")))
    }

    /// 0.82.0: 같은 쪽(앱 폴더끼리 / 시놀로지끼리) 파일을 다른 폴더로 옮긴다. 덮어쓰지 않는다.
    /// 부르는 쪽이 대상에 같은 이름이 없는지 미리 보고, 끝난 뒤 stat_paths 로 결과를 확인한다.
    /// 앱 폴더는 직접 rename, 시놀로지는 내 DSM 세션으로 File Station CopyMove(remove_src) 를 시작하고 끝날 때까지 기다린다.
    pub async fn move_files(&self, c: &DsmCredentials, account: &str, paths: &[String], dest_dir: &str) -> Result<(), DsmError> {
        let d = dest_dir.trim_end_matches('/');
        if !path_ok(d) || paths.is_empty() || paths.iter().any(|p| !path_ok(p) || p.matches('/').count() < 2) {
            return Err(DsmError::PermissionDenied);
        }
        let lib = d.starts_with(crate::config::LIB_PREFIX);
        if paths.iter().any(|p| p.starts_with(crate::config::LIB_PREFIX) != lib) {
            return Err(DsmError::PermissionDenied);
        }
        if lib {
            let Some(l) = self.local() else { return Err(DsmError::PermissionDenied) };
            let Some(to_dir) = l.real_dir(account, d) else { return Err(DsmError::PermissionDenied) };
            let mut moves = Vec::new();
            for p in paths {
                let k = p.rfind('/').unwrap_or(0);
                let Some(dir) = l.real_dir(account, &p[..k]) else { return Err(DsmError::PermissionDenied) };
                moves.push((dir.join(&p[k + 1..]), to_dir.join(&p[k + 1..])));
            }
            let r = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                for (from, to) in moves {
                    if std::fs::symlink_metadata(&to).is_ok() {
                        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
                    }
                    std::fs::rename(&from, &to)?;
                }
                Ok(())
            })
            .await
            .map_err(|_| DsmError::Unavailable("join".into()))?;
            return match r {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(DsmError::Unavailable("exists".into())),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => Err(DsmError::PermissionDenied),
                Err(e) => Err(DsmError::Unavailable(format!("move: {}", e.kind()))),
            };
        }
        let Some(h) = self.http_for(c) else { return Err(DsmError::PermissionDenied) };
        let arr = serde_json::to_string(paths).unwrap_or_default();
        let r = h
            .call(&[
                ("api", "SYNO.FileStation.CopyMove"),
                ("version", "3"),
                ("method", "start"),
                ("path", &arr),
                ("dest_folder_path", d),
                ("overwrite", "false"),
                ("remove_src", "true"),
                ("_sid", &c.sid),
            ])
            .await
            .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
        if !success(&r) {
            let code = error_code(&r);
            if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
                return Err(DsmError::SessionExpired);
            }
            if code.map(|c| UPLOAD_DENIED.contains(&c) || DELETE_DENIED.contains(&c)).unwrap_or(false) {
                return Err(DsmError::PermissionDenied);
            }
            return Err(DsmError::Unavailable(format!("move error {code:?}")));
        }
        let Some(task) = r.get("data").and_then(|d| d.get("taskid")).and_then(|v| v.as_str()).map(|s| s.to_string()) else {
            return Err(DsmError::Unavailable("move: no task".into()));
        };
        // 끝날 때까지 기다린다 (같은 볼륨 안 옮기기는 보통 바로 끝난다. 다른 볼륨이면 복사라 오래 걸릴 수 있다)
        let t0 = std::time::Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let s = h
                .call(&[("api", "SYNO.FileStation.CopyMove"), ("version", "3"), ("method", "status"), ("taskid", &task), ("_sid", &c.sid)])
                .await
                .map_err(|_| DsmError::Unavailable("ConnectionError".into()))?;
            if !success(&s) {
                let code = error_code(&s);
                if code.map(|c| SESSION_INVALID.contains(&c)).unwrap_or(false) {
                    return Err(DsmError::SessionExpired);
                }
                return Err(DsmError::Unavailable(format!("move status error {code:?}")));
            }
            if s.get("data").and_then(|d| d.get("finished")) == Some(&J::Bool(true)) {
                return Ok(());
            }
            if t0.elapsed() > Duration::from_secs(30 * 60) {
                return Err(DsmError::Unavailable("move: timeout".into()));
            }
        }
    }
}

/// 0.82.4: 지우기 전 점검 결과
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ident {
    /// 색인한 그 파일 그대로
    Same,
    /// 이미 없다
    Gone,
    /// 다른 파일이거나 바뀌었거나 확인할 수 없다 (지우면 안 된다)
    Changed,
}

/// 수정 시각(초)이 색인한 값(나노초)과 2초 안으로 같은가. 한쪽이라도 모르면 크기만 믿는다(true).
fn mtime_close(got_s: Option<i64>, indexed_ns: Option<i64>) -> bool {
    match (got_s, indexed_ns) {
        (Some(g), Some(ns)) if ns > 0 => (g - ns / 1_000_000_000).abs() <= 2,
        _ => true,
    }
}

/// 0.82.0: 앱 안 경로 모양 검사 (절대 경로, 빈 칸·./.. 없음, 와일드카드·NUL 없음)
fn path_ok(p: &str) -> bool {
    p.starts_with('/') && p.len() <= 2048 && !p.contains(['\0', '*', '?']) && p.split('/').skip(1).all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// DSM 목록 항목의 내 쓰기 권한. 공유 폴더(share)는 share_right(RW/RO/NA), 그 아래 폴더는 ACL 방식일 때의 acl.write. 확실하지 않으면 None.
fn right_from_item(f: &J, share: bool) -> Option<bool> {
    let perm = f.get("additional")?.get("perm")?;
    // 0.80.2 (실기기 응답에서 확인한 항목): 읽기 전용 공유 폴더, 수정 금지(고급 권한)면 쓸 수 없다
    if perm.get("is_share_readonly").and_then(|v| v.as_bool()) == Some(true)
        || perm.get("adv_right").and_then(|a| a.get("disable_modify")).and_then(|v| v.as_bool()) == Some(true)
    {
        return Some(false);
    }
    if share {
        match perm.get("share_right").and_then(|v| v.as_str()) {
            Some("RW") => return Some(true),
            Some("RO") | Some("NA") => return Some(false),
            _ => {}
        }
    }
    if perm.get("is_acl_mode").and_then(|v| v.as_bool()) == Some(true) {
        return perm.get("acl").and_then(|a| a.get("write")).and_then(|w| w.as_bool());
    }
    None
}

fn py_type_name(v: &J) -> &'static str {
    match v {
        J::Null => "NoneType",
        J::Bool(_) => "bool",
        J::Number(n) if n.is_f64() => "float",
        J::Number(_) => "int",
        J::String(_) => "str",
        J::Array(_) => "list",
        J::Object(_) => "dict",
    }
}

#[cfg(test)]
mod tests {
    use super::path_ok;

    #[test]
    fn move_rename_paths() {
        assert!(path_ok("/home/Photos/2026 여행"));
        assert!(path_ok("/@lib/library-homes/mina/Uploads/a (1).jpg"));
        for bad in ["", "home/x", "/home//x", "/home/./x", "/home/../x", "/home/x/", "/home/*.jpg", "/home/a?b", "/home/a\0b"] {
            assert!(!path_ok(bad), "{bad:?}");
        }
    }
}
