//! 앱 세션. 브라우저에는 무작위 토큰만 주고, DSM sid 는 암호화해서 서버 DB 에만 둔다.
use anyhow::Result;
use serde_json::json;

use crate::args;
use crate::config::Settings;
use crate::db::{Db, RowExt};
use crate::dsm::DsmCredentials;
use crate::util;

pub const MAX_TOKEN_LENGTH: usize = 200;
pub const TOUCH_INTERVAL_SECONDS: i64 = 60;
/// 인증 결과를 메모리에 두는 시간. 권한 캐시의 허용 TTL(AUTHZ_ALLOW_TTL_SECONDS 기본 45초)보다 길게 잡지 않는다.
/// 로그아웃·세션 폐기·계정 교체·재로그인은 시간이 지나기를 기다리지 않고 바로 지운다.
pub const AUTH_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(30);
const AUTH_CACHE_MAX: usize = 512;

pub fn new_token() -> String {
    util::token_urlsafe(32)
}

pub fn hash_token(token: &str) -> Vec<u8> {
    util::sha256(token.as_bytes()).to_vec()
}

/// DSM 자격을 암호화/복호화한다. 키는 APP_SESSION_SECRET 에서 HKDF 로 유도한다 (예전 파이썬 구현과 같은 키).
#[derive(Clone)]
pub struct Vault {
    key_b64: String,
}

impl Vault {
    pub fn new(secret: &str) -> Result<Self> {
        if secret.len() < crate::config::MIN_SECRET_LENGTH {
            anyhow::bail!("session secret too short");
        }
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(None, secret.as_bytes());
        let mut okm = [0u8; 32];
        hk.expand(b"gallery/dsm-credentials", &mut okm).map_err(|_| anyhow::anyhow!("hkdf"))?;
        Ok(Vault { key_b64: util::b64url(&okm) })
    }
    fn fernet(&self) -> fernet::Fernet {
        fernet::Fernet::new(&self.key_b64).expect("fernet key")
    }
    pub fn seal(&self, c: &DsmCredentials) -> Vec<u8> {
        let payload = util::py_json_dumps(&json!({"sid": c.sid, "token": c.synotoken}), true, false);
        self.fernet().encrypt(payload.as_bytes()).into_bytes()
    }
    pub fn open(&self, blob: &[u8]) -> Option<DsmCredentials> {
        let s = std::str::from_utf8(blob).ok()?;
        let plain = self.fernet().decrypt(s).ok()?;
        let v: serde_json::Value = serde_json::from_slice(&plain).ok()?;
        let sid = v.get("sid")?.as_str()?.to_string();
        let token = v.get("token").and_then(|t| t.as_str()).map(|s| s.to_string());
        Some(DsmCredentials { sid, synotoken: token })
    }
}

pub fn csrf_token(secret: &str, token: &str) -> String {
    let mut msg = b"csrf:".to_vec();
    msg.extend_from_slice(token.as_bytes());
    util::hmac_hex(secret.as_bytes(), &msg)
}

pub fn verify_csrf(secret: &str, token: &str, provided: Option<&str>) -> bool {
    match provided {
        Some(p) if !p.is_empty() => util::ct_eq(&csrf_token(secret, token), p),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct AppSession {
    pub user_id: i64,
    pub account: String,
    pub is_admin: bool,
    pub token_hash: Vec<u8>,
    pub sealed_credentials: Vec<u8>,
    /// 앱 계정(자체 계정)으로 로그인한 세션인가. 거짓이면 시놀로지(DSM) 계정.
    pub local: bool,
}

#[derive(Clone)]
pub struct SessionService {
    absolute: i64,
    idle: i64,
    vault: Vault,
    cache: std::sync::Arc<std::sync::Mutex<AuthCache>>,
}

#[derive(Default)]
struct AuthCache {
    map: std::collections::HashMap<Vec<u8>, (AppSession, std::time::Instant)>,
    /// 테스트·진단용: DB 로 확인한 횟수 / 캐시로 답한 횟수
    db_checks: u64,
    cache_hits: u64,
}

impl SessionService {
    pub fn new(settings: &Settings) -> Result<Self> {
        Ok(SessionService {
            absolute: settings.session_absolute_seconds,
            idle: settings.session_idle_seconds,
            vault: Vault::new(&settings.session_secret)?,
            cache: Default::default(),
        })
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, AuthCache> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// 이 토큰의 캐시를 지운다
    pub fn invalidate(&self, token_hash: &[u8]) {
        self.cache().map.remove(token_hash);
    }
    /// 이 사용자의 모든 세션 캐시를 지운다 (계정 교체·재로그인으로 권한·관리자 여부가 바뀔 수 있을 때)
    pub fn invalidate_user(&self, user_id: i64) {
        self.cache().map.retain(|_, (s, _)| s.user_id != user_id);
    }
    /// (DB 로 확인한 횟수, 캐시로 답한 횟수)
    pub fn auth_stats(&self) -> (u64, u64) {
        let c = self.cache();
        (c.db_checks, c.cache_hits)
    }

    pub async fn create(&self, conn: &Db, user_id: i64, creds: &DsmCredentials, ip: Option<&str>, ua: Option<&str>) -> Result<String> {
        self.invalidate_user(user_id);
        conn.exec(
            "DELETE FROM sessions WHERE expires_at < now() - interval '1 day' OR revoked_at < now() - interval '1 day'",
            args![],
        )
        .await?;
        let token = new_token();
        let ua = ua.map(|u| util::trunc_chars(u, 300)).filter(|u| !u.is_empty());
        conn.exec(
            "INSERT INTO sessions (token_hash, user_id, dsm_credentials, expires_at, client_ip, user_agent) \
             VALUES (%s, %s, %s, now() + make_interval(secs => %s::float8), %s, %s)",
            args![hash_token(&token), user_id, self.vault.seal(creds), self.absolute, ip, ua],
        )
        .await?;
        Ok(token)
    }

    pub async fn authenticate(&self, conn: &Db, token: Option<&str>) -> Result<Option<AppSession>> {
        let Some(token) = token.filter(|t| !t.is_empty() && t.len() <= MAX_TOKEN_LENGTH) else { return Ok(None) };
        let th = hash_token(token);
        {
            let mut c = self.cache();
            if let Some((sess, until)) = c.map.get(&th) {
                if std::time::Instant::now() < *until {
                    let sess = sess.clone();
                    c.cache_hits += 1;
                    return Ok(Some(sess));
                }
                c.map.remove(&th);
            }
            c.db_checks += 1;
        }
        let row = conn
            .q1(
                "SELECT u.id, u.dsm_account, u.is_admin, s.dsm_credentials FROM sessions s JOIN users u ON u.id = s.user_id \
                 WHERE s.token_hash = %s AND s.revoked_at IS NULL AND s.expires_at > now() \
                 AND s.last_seen_at > now() - make_interval(secs => %s::float8)",
                args![th.clone(), self.idle],
            )
            .await?;
        let Some(row) = row else { return Ok(None) };
        conn.exec(
            "UPDATE sessions SET last_seen_at = now() WHERE token_hash = %s AND last_seen_at < now() - make_interval(secs => %s::float8)",
            args![th.clone(), TOUCH_INTERVAL_SECONDS],
        )
        .await?;
        let sess = AppSession {
            user_id: row.i64(0),
            account: row.s(1),
            is_admin: row.bool(2),
            token_hash: th.clone(),
            sealed_credentials: row.obytes(3).unwrap_or_default(),
            local: false,
        };
        // 세션을 캐시에 넣기 전에 한 번만 풀어 본다
        let sess = AppSession { local: self.vault.open(&sess.sealed_credentials).map(|c| crate::dsm::is_local_sid(&c)).unwrap_or(false), ..sess };
        {
            let mut c = self.cache();
            let now = std::time::Instant::now();
            if c.map.len() >= AUTH_CACHE_MAX {
                c.map.retain(|_, (_, until)| now < *until);
                if c.map.len() >= AUTH_CACHE_MAX {
                    c.map.clear();
                }
            }
            c.map.insert(th, (sess.clone(), now + AUTH_CACHE_TTL));
        }
        Ok(Some(sess))
    }

    pub fn credentials(&self, s: &AppSession) -> Option<DsmCredentials> {
        self.vault.open(&s.sealed_credentials)
    }
    pub fn open_credentials(&self, sealed: &[u8]) -> Option<DsmCredentials> {
        self.vault.open(sealed)
    }
    pub async fn revoke(&self, conn: &Db, token_hash: &[u8]) -> Result<()> {
        // DB 를 바꾸기 전에 캐시부터 지운다 (실패해도 캐시가 남아 있지 않게)
        self.invalidate(token_hash);
        conn.exec(
            "UPDATE sessions SET revoked_at = now() WHERE token_hash = %s AND revoked_at IS NULL",
            args![token_hash.to_vec()],
        )
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vault_roundtrip() {
        let v = Vault::new("x".repeat(40).as_str()).unwrap();
        let c = DsmCredentials { sid: "abc".into(), synotoken: None };
        let s = v.seal(&c);
        assert_eq!(v.open(&s), Some(c));
    }

    // ---- 인증 캐시: 실제 PostgreSQL 이 필요하다 (TEST_DATABASE_URL 이 없으면 건너뛴다)
    async fn fixture(name: &str) -> Option<(SessionService, deadpool_postgres::Pool, crate::config::Settings)> {
        let url = std::env::var("TEST_DATABASE_URL").ok()?;
        let schema = format!("sesscache_{name}");
        let admin = crate::db::connect_raw(&url).await.unwrap();
        admin
            .batch_execute(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};
                 CREATE TABLE {schema}.users (id bigint PRIMARY KEY, dsm_account text NOT NULL, is_admin boolean NOT NULL DEFAULT false);
                 CREATE TABLE {schema}.sessions (token_hash bytea PRIMARY KEY, user_id bigint NOT NULL, dsm_credentials bytea,
                   expires_at timestamptz NOT NULL, revoked_at timestamptz, last_seen_at timestamptz NOT NULL DEFAULT now(),
                   client_ip text, user_agent text);
                 INSERT INTO {schema}.users VALUES (1,'alice',false),(2,'other',false);"
            ))
            .await
            .unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        let pool = crate::db::make_pool(&format!("{url}{sep}options=-c%20search_path%3D{schema}"), 2, std::time::Duration::from_secs(5)).unwrap();
        let settings = crate::config::test_settings_sources("shared:shared:/s=/photo");
        Some((SessionService::new(&settings).unwrap(), pool, settings))
    }
    fn creds() -> DsmCredentials {
        DsmCredentials { sid: "sid".into(), synotoken: None }
    }

    #[test]
    fn cache_ttl_is_not_longer_than_authz_allow_ttl() {
        let settings = crate::config::test_settings_sources("shared:shared:/s=/photo");
        assert!(AUTH_CACHE_TTL.as_secs_f64() <= settings.authz_allow_ttl_seconds, "인증 캐시 TTL 이 권한 캐시 허용 TTL 보다 길다");
    }

    #[tokio::test]
    async fn second_authenticate_is_answered_from_cache() {
        let Some((svc, pool, _)) = fixture("hit").await else { return };
        let conn = crate::db::get(&pool).await.unwrap();
        let tok = svc.create(&conn, 1, &creds(), Some("1.1.1.1"), None).await.unwrap();
        assert!(svc.authenticate(&conn, Some(&tok)).await.unwrap().is_some());
        assert_eq!(svc.auth_stats(), (1, 0), "처음은 DB 로 확인");
        for _ in 0..5 {
            assert_eq!(svc.authenticate(&conn, Some(&tok)).await.unwrap().unwrap().account, "alice");
        }
        assert_eq!(svc.auth_stats(), (1, 5), "다음 5번은 DB 를 거치지 않는다");
        // 잘못된 토큰은 캐시에도 DB 결과에도 남지 않고 계속 거부된다
        assert!(svc.authenticate(&conn, Some("nope")).await.unwrap().is_none());
        assert!(svc.authenticate(&conn, Some("nope")).await.unwrap().is_none());
        assert_eq!(svc.auth_stats().0, 3);
    }

    #[tokio::test]
    async fn revoke_and_logout_take_effect_immediately() {
        let Some((svc, pool, _)) = fixture("revoke").await else { return };
        let conn = crate::db::get(&pool).await.unwrap();
        let tok = svc.create(&conn, 1, &creds(), None, None).await.unwrap();
        let a = svc.authenticate(&conn, Some(&tok)).await.unwrap().unwrap();
        assert!(svc.authenticate(&conn, Some(&tok)).await.unwrap().is_some(), "캐시가 신선한 상태");
        // 세션 폐기 (DSM 이 세션을 끝냈을 때, 다른 기기 로그아웃, 권한 판정 중 세션 만료도 모두 revoke 를 지난다)
        svc.revoke(&conn, &a.token_hash).await.unwrap();
        assert!(svc.authenticate(&conn, Some(&tok)).await.unwrap().is_none(), "폐기 직후 거부");
        // 로그아웃 경로
        let tok2 = svc.create(&conn, 1, &creds(), None, None).await.unwrap();
        assert!(svc.authenticate(&conn, Some(&tok2)).await.unwrap().is_some());
        assert!(svc.authenticate(&conn, Some(&tok2)).await.unwrap().is_some());
        crate::auth::logout(&pool, &svc, &crate::dsm::DsmClient::Unverified, Some(&tok2)).await.unwrap();
        assert!(svc.authenticate(&conn, Some(&tok2)).await.unwrap().is_none(), "로그아웃 직후 거부");
    }

    #[tokio::test]
    async fn account_replacement_and_relogin_drop_cache() {
        let Some((svc, pool, _)) = fixture("user").await else { return };
        let conn = crate::db::get(&pool).await.unwrap();
        let t1 = svc.create(&conn, 1, &creds(), None, None).await.unwrap();
        let t2 = svc.create(&conn, 2, &creds(), None, None).await.unwrap();
        assert!(svc.authenticate(&conn, Some(&t1)).await.unwrap().is_some());
        assert!(svc.authenticate(&conn, Some(&t2)).await.unwrap().is_some());
        // DSM 계정이 다시 만들어져 옛 사용자의 세션을 모두 지울 때 (auth.rs)
        svc.invalidate_user(1);
        conn.exec("DELETE FROM sessions WHERE user_id = %s", crate::args![1i64]).await.unwrap();
        assert!(svc.authenticate(&conn, Some(&t1)).await.unwrap().is_none(), "계정 교체 직후 옛 세션 거부");
        assert!(svc.authenticate(&conn, Some(&t2)).await.unwrap().is_some(), "다른 사용자의 캐시는 그대로");
        // 재로그인(create)은 관리자 여부 같은 바뀐 값을 바로 반영한다
        let t3 = svc.create(&conn, 2, &creds(), None, None).await.unwrap();
        conn.exec("UPDATE users SET is_admin = true WHERE id = %s", crate::args![2i64]).await.unwrap();
        svc.invalidate_user(2);
        assert!(svc.authenticate(&conn, Some(&t3)).await.unwrap().unwrap().is_admin);
    }

    #[tokio::test]
    async fn expired_cache_entry_goes_back_to_db() {
        let Some((svc, pool, _)) = fixture("ttl").await else { return };
        let conn = crate::db::get(&pool).await.unwrap();
        let tok = svc.create(&conn, 1, &creds(), None, None).await.unwrap();
        svc.authenticate(&conn, Some(&tok)).await.unwrap().unwrap();
        for (_, until) in svc.cache().map.values_mut() {
            *until = std::time::Instant::now() - std::time::Duration::from_millis(1);
        }
        svc.authenticate(&conn, Some(&tok)).await.unwrap().unwrap();
        assert_eq!(svc.auth_stats(), (2, 0), "TTL 이 지나면 DB 를 다시 본다");
    }
}
