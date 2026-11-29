//! 환경 변수 설정 (예전 app/config.py, dburl.py, secretfile.py).
use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};

pub const SOURCE_TYPES: [&str; 3] = ["home", "shared", "homes"];
pub const HOMES_PHOTO_DIR: &str = "Photos";
pub const MIN_SECRET_LENGTH: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub key: String,
    pub type_: String,
    pub root: String,
    pub dsm_path: String,
    /// 앱 전용 폴더(library)인가. 참이면 DSM 에 권한을 묻지 않고 앱 규칙으로만 정한다: shared 는 모든 계정, homes/<계정>/Photos 는 주인.
    /// 거짓이면 시놀로지 폴더다: 시놀로지(DSM) 계정으로 로그인한 사람만, DSM 권한대로 본다.
    pub local: bool,
    /// homes 소스에서 개인 폴더가 <계정>/Photos 가 아니라 <계정> 그 자체인가 (0.77.0: 앱 폴더 library/users/<계정>).
    /// 시놀로지 홈 폴더는 다른 문서가 섞여 있어 Photos 아래만 보지만, 앱 폴더는 사진 전용이라 그 단계가 필요 없다.
    pub flat: bool,
}

/// 앱 전용 폴더의 앱 안 경로 앞부분 (DSM 경로와 겹치지 않게)
pub const LIB_PREFIX: &str = "/@lib/";
/// 앱 폴더 소스의 key (0.75.0 부터 같은 이름: 색인된 폴더 행이 이 이름으로 묶여 있다)
pub const LIBRARY_KEY: &str = "library-homes";
/// 앱 폴더 바로 아래에서 계정 폴더가 아닌 이름 (예전 구조의 폴더). 이 이름으로는 앱 계정을 만들 수 없고, 색인하지도 않는다.
pub const LIBRARY_RESERVED: [&str; 4] = ["shared", "users", "photo", "homes"];

impl Source {
    /// home 소스의 소유자 (DSM 경로 /homes/<계정>/... 에서 얻는다). 소문자.
    pub fn owner(&self) -> Option<String> {
        if self.type_ != "home" {
            return None;
        }
        re!(r"^/homes/([^/]+)(?:/|$)").captures(&self.dsm_path).map(|c| c[1].to_lowercase())
    }
    pub fn allows_dir(&self, rel: &str) -> bool {
        if self.type_ != "homes" || rel.is_empty() {
            return true;
        }
        let parts: Vec<&str> = rel.split('/').collect();
        if self.flat {
            return !(self.local && LIBRARY_RESERVED.contains(&parts[0].to_lowercase().as_str()));
        }
        parts.len() == 1 || parts[1] == HOMES_PHOTO_DIR
    }
    pub fn allows_file(&self, rel: &str) -> bool {
        if self.type_ != "homes" {
            return true;
        }
        let parts: Vec<&str> = rel.split('/').collect();
        if self.flat {
            return parts.len() >= 2 && self.allows_dir(parts[0]);
        }
        parts.len() >= 3 && parts[1] == HOMES_PHOTO_DIR
    }
    pub fn owner_of(&self, rel: &str) -> Option<String> {
        if self.type_ == "home" {
            return self.owner();
        }
        if self.type_ == "homes" {
            let parts: Vec<&str> = rel.split('/').collect();
            if self.flat {
                return Some(parts[0].to_lowercase()).filter(|a| !a.is_empty() && self.allows_dir(a));
            }
            if parts.len() >= 2 && !parts[0].is_empty() && parts[1] == HOMES_PHOTO_DIR {
                return Some(parts[0].to_lowercase());
            }
        }
        None
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub database_url: String,
    pub sources: Vec<Source>,
    pub watch_debounce_seconds: f64,
    pub stable_seconds: f64,
    pub worker_concurrency: usize,
    pub warm_interval_minutes: f64,
    pub app_timezone: String,
    pub ffprobe_timeout_seconds: f64,
    pub derivative_root: String,
    pub geo_dir: String,
    pub env_enabled: bool,
    pub env_daily_call_cap: i64,
    pub env_min_interval_seconds: f64,
    /// 라이브포토 변환에 읽어들일 파일 한 개의 최대 크기(MB). LIVE_MAX_MB, 기본 64.
    pub live_max_mb: i64,
    pub derive_max_pixels: i64,
    pub derive_timeout_seconds: f64,
    pub grid_clips: bool,
    pub media_url: String,
    pub session_secret: String,
    pub session_idle_seconds: i64,
    pub session_absolute_seconds: i64,
    pub authz_allow_ttl_seconds: f64,
    pub authz_deny_ttl_seconds: f64,
    pub reconcile_interval_minutes: f64,
    pub full_reconcile_interval_hours: f64,
    pub cache_cleanup_interval_hours: f64,
    pub cache_missing_retention_days: i64,
    pub authz_list_ttl_seconds: f64,
    pub authz_list_max_stale_seconds: f64,
    pub thumb_cache_max_age_seconds: i64,
    pub thumb_cache_swr_seconds: i64,
    pub dsm_keepalive_seconds: f64,
    pub authz_allow_stale_seconds: f64,
    pub media_wait_seconds: f64,
    pub interactive_workers: usize,
    pub timeline_refresh_budget_seconds: f64,
    pub upload_enabled: bool,
    /// 0.82.4: 0 이면 사진 삭제를 모두 끈다 (읽기 전용 마운트(:ro)로 삭제를 막던 것을 대신하는 운영자의 명시적 스위치)
    pub delete_enabled: bool,
    pub upload_dest: String,
    pub upload_max_mb: i64,
    pub app_base_url: String,
    pub cookie_secure: bool,
    pub web_dist: String,
    /// 앱 계정(자체 계정)을 쓰는가: AUTH_MODE=local 또는 hybrid
    pub auth_local: bool,
    /// 시놀로지(DSM) 계정으로도 로그인하는가: AUTH_MODE=dsm 또는 hybrid
    pub auth_dsm: bool,
    pub dsm_base_url: String,
    pub dsm_verify_tls: bool,
    pub dsm_timeout_seconds: f64,
    pub map_tiles_url: String,
    pub map_glyphs_url: String,
    pub map_attribution: String,
    pub upload_tmp: String,
}

pub type SharedSettings = Arc<Settings>;

impl Settings {
    pub fn tz(&self) -> chrono_tz::Tz {
        self.app_timezone.parse().unwrap_or(chrono_tz::Asia::Seoul)
    }
    pub fn map_origins(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for u in [&self.map_tiles_url, &self.map_glyphs_url] {
            if let Some(c) = re!(r"^(https://[^/{}]+)").captures(u) {
                let o = c[1].to_string();
                if !out.contains(&o) {
                    out.push(o);
                }
            }
        }
        out
    }
    pub fn app_origins(&self) -> Vec<String> {
        self.app_base_url
            .split(',')
            .map(|o| o.trim().trim_end_matches('/').to_string())
            .filter(|o| !o.is_empty())
            .collect()
    }
    pub fn source(&self, key: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.key == key)
    }
}

pub fn parse_sources(raw: &str) -> Result<Vec<Source>> {
    let mut sources: Vec<Source> = Vec::new();
    for item in raw.split(',').map(|s| s.trim()) {
        if item.is_empty() {
            continue;
        }
        let parts: Vec<&str> = item.splitn(3, ':').collect();
        if parts.len() != 3 {
            bail!("NAS_SOURCES 항목은 'key:type:/path' 형식이어야 한다");
        }
        let (key, type_, rest) = (parts[0], parts[1], parts[2]);
        let (root, dsm_path) = match rest.split_once('=') {
            Some((a, b)) => (a, b),
            None => (rest, ""),
        };
        if !re!(r"^[a-z0-9_-]+$").is_match(key) {
            bail!("NAS_SOURCES key는 [a-z0-9_-]만 허용한다");
        }
        if !SOURCE_TYPES.contains(&type_) {
            bail!("NAS_SOURCES type은 home, shared, homes 중 하나여야 한다");
        }
        if !root.starts_with('/') {
            bail!("NAS_SOURCES 경로는 절대 경로여야 한다");
        }
        let dsm_path = dsm_path.trim_end_matches('/');
        if !dsm_path.is_empty() && !dsm_path.starts_with('/') {
            bail!("NAS_SOURCES DSM 경로는 절대 경로여야 한다");
        }
        if type_ == "home" && !dsm_path.is_empty() && !re!(r"^/homes/([^/]+)(?:/|$)").is_match(dsm_path) {
            bail!("home 소스의 DSM 경로는 /homes/<계정>/... 이어야 한다");
        }
        if type_ == "homes" && !dsm_path.is_empty() && dsm_path != "/homes" {
            bail!("homes 소스의 DSM 경로는 /homes 여야 한다");
        }
        let r = root.trim_end_matches('/');
        sources.push(Source {
            key: key.into(),
            type_: type_.into(),
            root: if r.is_empty() { "/".into() } else { r.into() },
            dsm_path: dsm_path.into(),
            local: false,
            flat: false,
        });
    }
    let mut keys: Vec<&str> = sources.iter().map(|s| s.key.as_str()).collect();
    keys.sort();
    keys.dedup();
    if keys.len() != sources.len() {
        bail!("NAS_SOURCES key가 중복되었다");
    }
    if sources.is_empty() {
        bail!("NAS_SOURCES가 비어 있다");
    }
    Ok(sources)
}

fn https_or_empty(v: &str, name: &str) -> Result<String> {
    let v = v.trim();
    if !v.is_empty() && !re!(r"^https://[^/{}\s]+/").is_match(v) {
        bail!("{name} 은 https:// 로 시작하는 주소이거나 비어 있어야 한다");
    }
    Ok(v.to_string())
}

// ---------------- secretfile

pub const KNOWN_DEFAULT_SECRETS: [&str; 1] = ["O5v97hWfHQxcb3yVp8g6aTIqMRrt0LJPenj2ZYi1XmGEBwND"];

pub fn secret_path(env: &HashMap<String, String>) -> String {
    env.get("APP_SECRET_FILE").cloned().unwrap_or_else(|| "/app-secrets/session_secret".into())
}

pub fn read_secret(path: &str) -> String {
    match std::fs::read_to_string(path) {
        Ok(s) => {
            let v = s.trim().to_string();
            if v.len() >= 32 {
                v
            } else {
                String::new()
            }
        }
        Err(_) => String::new(),
    }
}

/// 비밀값 파일 권한을 0640 + 그룹 SECRET_FILE_GID(api 의 gid)로 맞춘다.
/// 다른 로컬 사용자는 읽지 못하고, worker 와 api 만 읽는다 (worker 는 compose 의 group_add 로 그 그룹의 구성원이다).
/// 그룹을 바꾸지 못하면 api 가 읽을 수 없으므로 0644 로 두고 경고한다.
fn lock_down(path: &str) {
    use std::os::unix::fs::PermissionsExt;
    let gid = std::env::var("SECRET_FILE_GID").ok().and_then(|v| v.trim().parse::<u32>().ok());
    let mode = match gid {
        Some(g) => match std::os::unix::fs::chown(path, None, Some(g)) {
            Ok(()) => 0o640,
            Err(e) => {
                tracing::warn!("cannot set group {g} on {path} ({:?}); leaving it world-readable so the api can read it", e.kind());
                0o644
            }
        },
        None => 0o644,
    };
    if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)) {
        tracing::warn!("cannot set permissions on {path} ({:?})", e.kind());
    }
}

/// 비밀값 파일이 없으면 만든다 (worker). 새로 만들면 true.
/// 이미 있으면 권한만 다시 조인다 (예전 설치에서 0644 로 만들어진 파일).
pub async fn ensure_secret(path: &str, database_url: Option<&str>) -> bool {
    if !read_secret(path).is_empty() {
        lock_down(path);
        return false;
    }
    let dir = std::path::Path::new(path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let r = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let tmp = format!("{path}.tmp");
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            // 처음부터 0600 으로 만든다 (rename 전에 다른 사용자가 읽을 틈이 없다). 최종 권한은 lock_down 이 정한다.
            let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
            f.write_all(crate::util::token_urlsafe(48).as_bytes())?;
        }
        lock_down(&tmp);
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if let Err(e) = r {
        tracing::warn!("cannot create session secret file ({path}): {:?}", e.kind());
        return false;
    }
    tracing::info!("created a new session secret file; all sessions are signed out once");
    if let Some(url) = database_url {
        match crate::db::connect_raw(url).await {
            Ok(c) => {
                if let Err(e) = c.batch_execute("DELETE FROM sessions").await {
                    tracing::warn!("could not clear sessions ({e})");
                }
            }
            Err(e) => tracing::warn!("could not clear sessions ({e})"),
        }
    }
    true
}

// ---------------- dburl

pub fn resolve_db_url(url: &str, env: &HashMap<String, String>) -> String {
    let Ok(mut u) = url::Url::parse(url) else { return url.to_string() };
    if u.password().is_some() || u.username().is_empty() {
        return url.to_string();
    }
    let path = env.get("POSTGRES_PASSWORD_FILE").cloned().unwrap_or_else(|| "/app-secrets/postgres_password".into());
    let pw = std::fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default();
    if pw.is_empty() {
        return url.to_string();
    }
    let enc = percent_encoding::utf8_percent_encode(&pw, percent_encoding::NON_ALPHANUMERIC).to_string();
    if u.set_password(Some(&enc)).is_err() {
        return url.to_string();
    }
    u.to_string()
}

fn truthy_not(v: &str, falses: &[&str]) -> bool {
    !falses.contains(&v.trim().to_lowercase().as_str())
}

pub fn env_map() -> HashMap<String, String> {
    std::env::vars().collect()
}

pub fn load_settings() -> Result<Settings> {
    load_settings_from(&env_map())
}

pub fn load_settings_from(env: &HashMap<String, String>) -> Result<Settings> {
    let get = |k: &str, d: &str| env.get(k).cloned().unwrap_or_else(|| d.to_string());
    let f = |k: &str, d: f64| -> Result<f64> {
        match env.get(k) {
            Some(v) => v.trim().parse::<f64>().map_err(|_| anyhow!("{k} 값이 숫자가 아니다")),
            None => Ok(d),
        }
    };
    let i = |k: &str, d: i64| -> Result<i64> {
        match env.get(k) {
            Some(v) => v.trim().parse::<i64>().map_err(|_| anyhow!("{k} 값이 정수가 아니다")),
            None => Ok(d),
        }
    };
    let tz = get("APP_TIMEZONE", "Asia/Seoul");
    tz.parse::<chrono_tz::Tz>().map_err(|_| anyhow!("APP_TIMEZONE 이 올바르지 않다: {tz}"))?;
    let mut secret = get("APP_SESSION_SECRET", "");
    if KNOWN_DEFAULT_SECRETS.contains(&secret.as_str()) {
        secret.clear();
    }
    if secret.is_empty() {
        secret = read_secret(&secret_path(env));
    }
    if !secret.is_empty() && secret.len() < MIN_SECRET_LENGTH {
        bail!("APP_SESSION_SECRET 은 {MIN_SECRET_LENGTH}자 이상이어야 한다");
    }
    let dsm_base_url = get("DSM_BASE_URL", "").trim().trim_end_matches('/').to_string();
    if !dsm_base_url.is_empty() && !dsm_base_url.starts_with("http://") && !dsm_base_url.starts_with("https://") {
        bail!("DSM_BASE_URL 은 http:// 또는 https:// 로 시작해야 한다");
    }
    let database_url = env.get("DATABASE_URL").ok_or_else(|| anyhow!("DATABASE_URL 이 필요하다"))?;
    let upload_dest = {
        let v = get("UPLOAD_DEST", "/home/Photos/Uploads").trim().trim_end_matches('/').to_string();
        if v.is_empty() {
            "/home/Photos/Uploads".to_string()
        } else {
            v
        }
    };
    let auth_mode = get("AUTH_MODE", "dsm").trim().to_lowercase();
    if !["dsm", "local", "hybrid"].contains(&auth_mode.as_str()) {
        bail!("AUTH_MODE 는 dsm, local, hybrid 중 하나여야 한다");
    }
    let auth_local = auth_mode != "dsm";
    let auth_dsm = auth_mode != "local";
    let mut sources = parse_sources(&get("NAS_SOURCES", ""))?;
    if auth_local {
        // 앱 폴더(LIBRARY_ROOT/<계정> = 그 계정의 개인 폴더)를 소스에 더한다. 0.78.0: 앱 폴더에는 개인 폴더만 둔다 (공용 폴더 없음).
        // NAS_SOURCES 에 같은 key 가 있으면 그쪽을 쓴다.
        // local(시놀로지 없이): 앱 폴더가 있으면 그것만 쓴다 (NAS_SOURCES 의 시놀로지 폴더는 버린다).
        let lib = get("LIBRARY_ROOT", "").trim().trim_end_matches('/').to_string();
        if !lib.is_empty() {
            if !lib.starts_with('/') {
                bail!("LIBRARY_ROOT 는 절대 경로여야 한다");
            }
            if !auth_dsm {
                sources.clear();
            }
            if !sources.iter().any(|s| s.key == LIBRARY_KEY) {
                sources.push(Source { key: LIBRARY_KEY.into(), type_: "homes".into(), root: lib.clone(), dsm_path: String::new(), local: true, flat: true });
            }
        }
        for s in sources.iter_mut() {
            // local: 모든 소스가 앱 전용. hybrid: "=DSM 경로"를 안 적은 소스가 앱 전용.
            if !auth_dsm || s.dsm_path.is_empty() {
                if s.type_ == "home" {
                    bail!("앱 전용 폴더에는 home 소스를 쓸 수 없다 (homes 소스를 쓴다: <계정>/Photos)");
                }
                s.local = true;
                s.dsm_path = format!("{LIB_PREFIX}{}", s.key);
            }
        }
    }
    Ok(Settings {
        database_url: resolve_db_url(database_url, env),
        sources,
        watch_debounce_seconds: f("WATCH_DEBOUNCE_SECONDS", 3.0)?,
        stable_seconds: f("WORKER_STABLE_SECONDS", 5.0)?,
        worker_concurrency: i("WORKER_CONCURRENCY", 3)?.max(0) as usize,
        warm_interval_minutes: f("WARM_INTERVAL_MINUTES", 10.0)?,
        app_timezone: tz,
        ffprobe_timeout_seconds: f("FFPROBE_TIMEOUT_SECONDS", 30.0)?,
        derivative_root: get("DERIVATIVE_ROOT", "/app-data/derivatives"),
        geo_dir: get("GEO_DIR", "/app-geo"),
        env_enabled: truthy_not(&get("ENV_ENABLED", "1"), &["0", "false", "no", "off", ""]),
        env_daily_call_cap: i("ENV_DAILY_CALL_CAP", 3000)?,
        env_min_interval_seconds: f("ENV_MIN_INTERVAL_SECONDS", 1.5)?,
        live_max_mb: i("LIVE_MAX_MB", 64)?.clamp(1, 1024),
        derive_max_pixels: i("DERIVE_MAX_PIXELS", 200_000_000)?,
        derive_timeout_seconds: f("DERIVE_TIMEOUT_SECONDS", 60.0)?,
        grid_clips: ["1", "true", "yes", "on"].contains(&get("GRID_CLIPS", "1").trim().to_lowercase().as_str()),
        media_url: get("MEDIA_URL", "").trim().trim_end_matches('/').to_string(),
        session_secret: secret,
        session_idle_seconds: i("SESSION_IDLE_SECONDS", 2592000)?,
        session_absolute_seconds: i("SESSION_ABSOLUTE_SECONDS", 7776000)?,
        authz_allow_ttl_seconds: f("AUTHZ_ALLOW_TTL_SECONDS", 45.0)?,
        authz_deny_ttl_seconds: f("AUTHZ_DENY_TTL_SECONDS", 10.0)?,
        reconcile_interval_minutes: f("INDEX_INCREMENTAL_INTERVAL_MINUTES", 0.0)?,
        full_reconcile_interval_hours: f("INDEX_FULL_RECONCILIATION_INTERVAL_HOURS", 0.0)?,
        cache_cleanup_interval_hours: f("CACHE_CLEANUP_INTERVAL_HOURS", 6.0)?,
        cache_missing_retention_days: i("CACHE_MISSING_RETENTION_DAYS", 30)?,
        authz_list_ttl_seconds: f("AUTHZ_LIST_TTL_SECONDS", 300.0)?,
        authz_list_max_stale_seconds: f("AUTHZ_LIST_MAX_STALE_SECONDS", 86400.0)?,
        thumb_cache_max_age_seconds: i("THUMB_CACHE_MAX_AGE_SECONDS", 2592000)?,
        thumb_cache_swr_seconds: i("THUMB_CACHE_SWR_SECONDS", 604800)?,
        dsm_keepalive_seconds: f("DSM_KEEPALIVE_SECONDS", 120.0)?,
        authz_allow_stale_seconds: f("AUTHZ_ALLOW_STALE_SECONDS", 300.0)?,
        media_wait_seconds: f("MEDIA_WAIT_SECONDS", 8.0)?,
        interactive_workers: i("INTERACTIVE_WORKERS", 2)?.max(0) as usize,
        timeline_refresh_budget_seconds: f("TIMELINE_REFRESH_BUDGET_SECONDS", 3.0)?,
        upload_enabled: truthy_not(&get("UPLOAD_ENABLED", "1"), &["0", "false", "no"]),
        delete_enabled: truthy_not(&get("DELETE_ENABLED", "1"), &["0", "false", "no"]),
        upload_dest,
        upload_max_mb: 0,
        app_base_url: get("APP_BASE_URL", "").trim().to_string(),
        cookie_secure: truthy_not(&get("APP_COOKIE_SECURE", "true"), &["0", "false", "no"]),
        web_dist: get("WEB_DIST", ""),
        auth_local,
        auth_dsm,
        dsm_base_url,
        dsm_verify_tls: truthy_not(&get("DSM_API_VERIFY_TLS", "true"), &["0", "false", "no"]),
        dsm_timeout_seconds: f("DSM_TIMEOUT_SECONDS", 10.0)?,
        map_tiles_url: https_or_empty(&get("MAP_TILES_URL", "https://tiles.openfreemap.org/planet"), "MAP_TILES_URL")?,
        map_glyphs_url: https_or_empty(
            &get("MAP_GLYPHS_URL", "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf"),
            "MAP_GLYPHS_URL",
        )?,
        map_attribution: crate::util::trunc_chars(
            get("MAP_ATTRIBUTION", "© OpenMapTiles © OpenStreetMap contributors · OpenFreeMap").trim(),
            200,
        ),
        upload_tmp: get("UPLOAD_TMP_DIR", "/app-upload"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auth_modes_mark_library_sources() {
        let syn = "photo:shared:/mnt/nas/photo=/photo,homes:homes:/mnt/nas/homes=/homes";
        // dsm (기본): 예전 그대로, 앱 전용 폴더 없음
        let d = test_settings_mode("dsm", syn, "/mnt/lib");
        assert!(d.auth_dsm && !d.auth_local);
        assert_eq!(d.sources.len(), 2);
        assert!(d.sources.iter().all(|s| !s.local));
        // hybrid: 시놀로지 소스는 그대로, 앱 폴더(개인 전용) 하나가 더해진다
        let h = test_settings_mode("hybrid", syn, "/mnt/lib");
        assert!(h.auth_dsm && h.auth_local);
        let keys: Vec<_> = h.sources.iter().map(|s| (s.key.as_str(), s.local, s.root.as_str(), s.dsm_path.as_str())).collect();
        assert_eq!(
            keys,
            vec![
                ("photo", false, "/mnt/nas/photo", "/photo"),
                ("homes", false, "/mnt/nas/homes", "/homes"),
                ("library-homes", true, "/mnt/lib", "/@lib/library-homes"),
            ]
        );
        // local: 적힌 소스가 모두 앱 전용 (DSM 경로를 적었어도)
        let l = test_settings_mode("local", syn, "");
        assert!(!l.auth_dsm && l.auth_local);
        assert!(l.sources.iter().all(|s| s.local && s.dsm_path.starts_with(LIB_PREFIX)));
        // local + 앱 폴더: 앱 폴더만 쓴다 (적힌 시놀로지 소스는 버린다)
        let ll = test_settings_mode("local", syn, "/mnt/lib");
        let keys: Vec<_> = ll.sources.iter().map(|s| (s.key.as_str(), s.root.as_str(), s.flat)).collect();
        assert_eq!(keys, vec![("library-homes", "/mnt/lib", true)]);
        let u = &ll.sources[0];
        // 예전 구조의 폴더 이름은 계정 폴더로 보지 않는다
        assert!(!u.allows_dir("shared") && !u.allows_file("users/a.jpg") && u.owner_of("photo/x").is_none());
        assert_eq!(u.owner_of("Mina/trip/a.jpg").as_deref(), Some("mina"));
        assert!(u.allows_file("mina/a.jpg") && !u.allows_file("a.jpg") && u.allows_dir("mina/any"));
    }

    #[test]
    fn sources() {
        let s = parse_sources("photo:shared:/mnt/nas/photo=/photo,homes:homes:/mnt/nas/homes=/homes").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].dsm_path, "/homes");
        assert!(s[1].allows_file("alice/Photos/a.jpg"));
        assert!(!s[1].allows_file("alice/Docs/a.jpg"));
        assert_eq!(s[1].owner_of("Alice/Photos/x.jpg").as_deref(), Some("alice"));
        assert!(parse_sources("a:bad:/x").is_err());
    }
}

/// 테스트용 설정: 소스 하나(shared)를 주어진 경로에 둔다.
#[cfg(test)]
pub fn test_settings(shared_root: &str) -> Settings {
    test_settings_sources(&format!("shared:shared:{shared_root}=/photo"))
}

/// NAS_SOURCES 문자열을 직접 주는 테스트용 설정
#[cfg(test)]
pub fn test_settings_local(sources: &str) -> Settings {
    test_settings_mode("local", sources, "")
}

/// 방식(dsm|local|hybrid)과 LIBRARY_ROOT 를 주는 테스트용 설정
#[cfg(test)]
pub fn test_settings_mode(mode: &str, sources: &str, library_root: &str) -> Settings {
    let mut env = HashMap::new();
    env.insert("DATABASE_URL".to_string(), "postgres://u@127.0.0.1:1/t".to_string());
    env.insert("APP_SESSION_SECRET".to_string(), "0123456789abcdef0123456789abcdef0123".to_string());
    env.insert("AUTH_MODE".to_string(), mode.to_string());
    env.insert("DSM_BASE_URL".to_string(), "http://127.0.0.1:9".to_string());
    env.insert("NAS_SOURCES".to_string(), sources.to_string());
    env.insert("LIBRARY_ROOT".to_string(), library_root.to_string());
    load_settings_from(&env).expect("test settings")
}

#[cfg(test)]
pub fn test_settings_sources(sources: &str) -> Settings {
    let mut env = HashMap::new();
    env.insert("DATABASE_URL".to_string(), "postgres://u@127.0.0.1:1/t".to_string());
    env.insert("APP_SESSION_SECRET".to_string(), "0123456789abcdef0123456789abcdef0123".to_string());
    env.insert("DSM_BASE_URL".to_string(), "http://127.0.0.1:9".to_string());
    env.insert("NAS_SOURCES".to_string(), sources.to_string());
    load_settings_from(&env).expect("test settings")
}

/// 보기 범위 -> 소스 키 목록 (None = 전체). personal / shared, 또는 0.81.0 의 keys:<키,키> (설정의 "보이는 폴더"에서 켠 폴더만).
/// keys: 에 없는 키는 버린다. 하나도 남지 않으면 빈 목록(아무것도 안 보임)이다.
pub fn scope_keys(s: &Settings, v: &str) -> Option<Vec<String>> {
    if let Some(list) = v.strip_prefix("keys:") {
        let want: Vec<&str> = list.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).collect();
        return Some(s.sources.iter().filter(|x| want.contains(&x.key.as_str())).map(|x| x.key.clone()).collect());
    }
    if v != "personal" && v != "shared" {
        return None;
    }
    Some(s.sources.iter().filter(|x| (x.type_ == "shared") == (v == "shared")).map(|x| x.key.clone()).collect())
}
