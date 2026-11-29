//! 로그인 / 로그아웃 / 로그인 시도 제한 (예전 app/auth.py, login_limit.py).
//! 비밀번호는 DSM 로그인 호출에만 쓰고 저장하거나 기록하지 않는다.
use std::sync::Mutex;
use std::time::Instant;

use deadpool_postgres::Pool;
use serde_json::Value as J;

use crate::args;
use crate::config::Settings;
use crate::db::{self, Db, RowExt};
use crate::dsm::{DsmClient, DsmCredentials, DsmError};
use crate::sessions::{csrf_token, SessionService};
use crate::tx;

// ---------------- login_limit

pub const WINDOW_SECONDS: i64 = 900;
pub const MAX_FAILURES_PER_ACCOUNT_IP: i64 = 5;
pub const MAX_FAILURES_PER_IP: i64 = 20;

fn buckets(account: &str, ip: Option<&str>) -> (String, String) {
    let ip = ip.filter(|s| !s.is_empty()).unwrap_or("unknown");
    (format!("ai:{}|{}", account.to_lowercase(), ip), format!("ip:{ip}"))
}

pub async fn retry_after(conn: &Db, account: &str, ip: Option<&str>) -> anyhow::Result<Option<i64>> {
    let (a, b) = buckets(account, ip);
    let mut waits = Vec::new();
    for (bucket, limit) in [(a, MAX_FAILURES_PER_ACCOUNT_IP), (b, MAX_FAILURES_PER_IP)] {
        let rows = conn
            .q(
                "SELECT extract(epoch FROM at + make_interval(secs => %s::float8) - now()) FROM login_failures \
                 WHERE bucket = %s AND at > now() - make_interval(secs => %s::float8) ORDER BY at DESC LIMIT %s",
                args![WINDOW_SECONDS, bucket, WINDOW_SECONDS, limit],
            )
            .await?;
        if rows.len() as i64 >= limit {
            let last = rows.last().unwrap().f64(0);
            waits.push(1.max(last.trunc() as i64 + 1));
        }
    }
    Ok(waits.into_iter().max())
}

pub async fn record_failure(conn: &Db, account: &str, ip: Option<&str>) -> anyhow::Result<()> {
    conn.exec("DELETE FROM login_failures WHERE at < now() - interval '1 day'", args![]).await?;
    let (a, b) = buckets(account, ip);
    for bucket in [a, b] {
        conn.exec("INSERT INTO login_failures (bucket) VALUES (%s)", args![bucket]).await?;
    }
    Ok(())
}

pub async fn record_success(conn: &Db, account: &str, ip: Option<&str>) -> anyhow::Result<()> {
    conn.exec("DELETE FROM login_failures WHERE bucket = %s", args![buckets(account, ip).0]).await?;
    Ok(())
}

// ---------------- login

#[derive(Debug)]
pub enum LoginError {
    Failed,
    Blocked(i64),
    OtpRequired,
    Unavailable,
    Internal(anyhow::Error),
}

impl From<anyhow::Error> for LoginError {
    fn from(e: anyhow::Error) -> Self {
        LoginError::Internal(e)
    }
}
impl From<db::DbError> for LoginError {
    fn from(e: db::DbError) -> Self {
        LoginError::Internal(e.into())
    }
}

pub struct LoginResult {
    pub token: String,
    pub csrf: String,
    pub account: String,
    pub is_admin: bool,
    /// 앱 계정으로 로그인했는가
    pub local: bool,
}

fn account_ok(a: &str) -> bool {
    let n = a.chars().count();
    (1..=64).contains(&n) && a.chars().all(|c| c.is_ascii_alphanumeric() || "._@-".contains(c))
}

pub const MAX_PASSWORD_LENGTH: usize = 1024;

pub static LAST_PROBE: Mutex<Option<J>> = Mutex::new(None);
static PROBED: Mutex<bool> = Mutex::new(false);

#[allow(clippy::too_many_arguments)]
pub async fn login(
    pool: &Pool,
    settings: &Settings,
    sessions: &SessionService,
    dsm: &DsmClient,
    account: &str,
    password: &str,
    ip: Option<&str>,
    ua: Option<&str>,
    otp: Option<&str>,
    provider: Option<crate::dsm::Provider>,
) -> Result<LoginResult, LoginError> {
    let account = account.trim().to_string();
    if !account_ok(&account) || password.is_empty() || password.chars().count() > MAX_PASSWORD_LENGTH {
        if account_ok(&account) {
            let conn = db::get(pool).await?;
            record_failure(&conn, &account, ip).await?;
        }
        return Err(LoginError::Failed);
    }
    let wait = {
        let conn = db::get(pool).await?;
        retry_after(&conn, &account, ip).await?
    };
    if let Some(w) = wait {
        return Err(LoginError::Blocked(w));
    }
    let t_dsm = Instant::now();
    let result = match dsm.login(&account, password, otp, provider).await {
        Ok(r) => r,
        Err(DsmError::SecondFactorRequired) if otp.map(|o| o.is_empty()).unwrap_or(true) => return Err(LoginError::OtpRequired),
        Err(DsmError::InvalidCredentials) | Err(DsmError::SecondFactorRequired) => {
            let conn = db::get(pool).await?;
            record_failure(&conn, &account, ip).await?;
            return Err(LoginError::Failed);
        }
        Err(e) => {
            tracing::warn!("dsm login unavailable ({})", e.kind_name());
            return Err(LoginError::Unavailable);
        }
    };
    let uid = if dsm.is_http() || dsm.local().is_some() { dsm.fetch_uid(&result.credentials).await } else { None };
    let t_db = Instant::now();
    let normalized = if result.account.is_empty() { account.clone() } else { result.account.clone() }.to_lowercase();
    // 앱 폴더를 함께 쓰는 설치: 시놀로지 계정도 앱 폴더에 자기 개인 폴더(<계정>)를 갖는다. 로그인할 때 만들어 두어야 폴더 고르기에 보인다.
    if let Some(l) = dsm.local() {
        l.ensure_home(&normalized);
    }
    let (user_id, token, known_admin) = {
        let mut conn = db::get(pool).await?;
        let r: anyhow::Result<(i64, String, bool)> = tx!(conn, {
            let old = conn
                .q1("SELECT id, dsm_uid FROM users WHERE dsm_account = %s FOR UPDATE", args![normalized.clone()])
                .await?;
            if let Some(old) = old {
                let old_id = old.i64(0);
                let old_uid = old.oi64(1);
                if let (Some(u), Some(ou)) = (uid, old_uid) {
                    if ou != u {
                        tracing::warn!("dsm account was re-created (uid changed); starting a new user for it");
                        conn.exec(
                            "UPDATE users SET dsm_account = %s WHERE id = %s",
                            args![crate::util::trunc_chars(&format!("~{old_id}~{normalized}"), 200), old_id],
                        )
                        .await?;
                        sessions.invalidate_user(old_id);
                        conn.exec("DELETE FROM sessions WHERE user_id = %s", args![old_id]).await?;
                        conn.exec(
                            "UPDATE album_invitations SET status = 'revoked', resolved_at = now() WHERE invitee_account = %s AND status = 'pending'",
                            args![normalized.clone()],
                        )
                        .await?;
                    }
                }
            }
            let user_id = conn
                .q1(
                    "INSERT INTO users (dsm_account, is_admin, last_login_at, dsm_uid) VALUES (%s, %s, now(), %s) \
                     ON CONFLICT (dsm_account) DO UPDATE SET last_login_at = now(), dsm_uid = COALESCE(EXCLUDED.dsm_uid, users.dsm_uid) RETURNING id, is_admin",
                    args![normalized.clone(), result.is_admin, uid],
                )
                .await?
                .unwrap();
            // 시놀로지 계정의 관리자 여부는 로그인 뒤에 DSM 에 물어 고치므로, 지난번에 알아 둔 값을 응답에 쓴다 (화면이 바로 관리자 메뉴를 보이게)
            let known_admin = user_id.bool(1);
            let user_id = user_id.i64(0);
            if crate::dsm::is_local_sid(&result.credentials) {
                // 앱 계정: 관리자 여부는 계정 표가 정한다 (시놀로지 계정은 로그인 뒤에 DSM 에 물어 고친다)
                conn.exec("UPDATE users SET is_admin = %s WHERE id = %s", args![result.is_admin, user_id]).await?;
            }
            conn.exec(
                "UPDATE user_folder_access SET checked_at = LEAST(checked_at, now() - make_interval(secs => %s::float8)) WHERE user_id = %s",
                args![settings.authz_allow_ttl_seconds + 1.0, user_id],
            )
            .await?;
            let token = sessions.create(&conn, user_id, &result.credentials, ip, ua).await?;
            record_success(&conn, &account, ip).await?;
            Ok((user_id, token, known_admin))
        });
        r?
    };
    if t_dsm.elapsed().as_secs_f64() > 1.0 {
        tracing::warn!(
            "slow login: dsm {:.2}s, db {:.2}s",
            (t_db - t_dsm).as_secs_f64(),
            t_db.elapsed().as_secs_f64()
        );
    }
    check_admin_later(pool.clone(), dsm.clone(), user_id, result.credentials.clone());
    Ok(LoginResult {
        csrf: csrf_token(&settings.session_secret, &token),
        token,
        account: normalized,
        is_admin: if crate::dsm::is_local_sid(&result.credentials) { result.is_admin } else { known_admin },
        local: crate::dsm::is_local_sid(&result.credentials),
    })
}

fn check_admin_later(pool: Pool, dsm: DsmClient, user_id: i64, creds: DsmCredentials) {
    if !dsm.is_http() {
        return;
    }
    tokio::spawn(async move {
        let is_admin = dsm.fetch_is_admin(&creds).await;
        let first = {
            let mut p = PROBED.lock().unwrap();
            let f = !*p;
            *p = true;
            f
        };
        if first {
            let probe = dsm.probe_identity(&creds).await;
            tracing::info!("dsm identity probe: {}", crate::util::compact(&probe));
            *LAST_PROBE.lock().unwrap() = Some(probe);
        }
        match db::get(&pool).await {
            Ok(conn) => {
                if let Err(e) = conn.exec("UPDATE users SET is_admin = %s WHERE id = %s", args![is_admin, user_id]).await {
                    tracing::warn!("admin check failed ({e})");
                }
            }
            Err(e) => tracing::warn!("admin check failed ({e})"),
        }
    });
}

fn dsm_logout_later(dsm: DsmClient, creds: DsmCredentials) {
    tokio::spawn(async move {
        if let Err(e) = dsm.logout(&creds).await {
            tracing::warn!("dsm logout failed ({})", e.kind_name());
        }
    });
}

pub async fn logout(pool: &Pool, sessions: &SessionService, dsm: &DsmClient, token: Option<&str>) -> anyhow::Result<()> {
    let creds = {
        let conn = db::get(pool).await?;
        let Some(session) = sessions.authenticate(&conn, token).await? else { return Ok(()) };
        let creds = sessions.credentials(&session);
        sessions.revoke(&conn, &session.token_hash).await?;
        creds
    };
    if let Some(c) = creds {
        dsm_logout_later(dsm.clone(), c);
    }
    Ok(())
}

pub async fn revoke_sessions(
    pool: &Pool,
    sessions: &SessionService,
    dsm: &DsmClient,
    user_id: i64,
    keep: &[u8],
    only: Option<&str>,
) -> anyhow::Result<usize> {
    let rows = {
        let conn = db::get(pool).await?;
        let rows = conn
            .q(
                "SELECT token_hash, dsm_credentials FROM sessions WHERE user_id = %s AND revoked_at IS NULL AND token_hash <> %s \
                 AND (%s::text IS NULL OR encode(substr(token_hash, 1, 8), 'hex') = %s)",
                args![user_id, keep.to_vec(), only, only],
            )
            .await?;
        for r in &rows {
            sessions.revoke(&conn, &r.obytes(0).unwrap_or_default()).await?;
        }
        rows
    };
    for r in &rows {
        if let Some(c) = sessions.open_credentials(&r.obytes(1).unwrap_or_default()) {
            dsm_logout_later(dsm.clone(), c);
        }
    }
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_validation_bounds() {
        assert!(account_ok("a"));
        assert!(account_ok(&"a".repeat(64)));
        assert!(!account_ok(""));
        assert!(!account_ok(&"a".repeat(65)));
        for ok in ["alice", "Ali.Ce", "a_b-c@d", "user1"] {
            assert!(account_ok(ok), "{ok}");
        }
        for bad in ["a b", "a/b", "a\\b", "a;b", "a'b", "a\"b", "계정", "a\0b", "a\nb", "../x", "a$b", "a%b"] {
            assert!(!account_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn buckets_are_case_insensitive_and_handle_missing_ip() {
        let (a, ip) = buckets("AlicE", Some("1.2.3.4"));
        assert_eq!(a, "ai:alice|1.2.3.4");
        assert_eq!(ip, "ip:1.2.3.4");
        assert_eq!(buckets("alice", Some("1.2.3.4")).0, a);
        let (a, ip) = buckets("alice", None);
        assert_eq!((a.as_str(), ip.as_str()), ("ai:alice|unknown", "ip:unknown"));
        assert_eq!(buckets("alice", Some("")).1, "ip:unknown");
    }

    // 실제 PostgreSQL 이 필요하다. TEST_DATABASE_URL 이 없으면 건너뛴다. 테스트마다 따로 스키마를 만든다.
    async fn pool_with_schema(name: &str) -> Option<deadpool_postgres::Pool> {
        let url = std::env::var("TEST_DATABASE_URL").ok()?;
        let schema = format!("authtest_{name}");
        let admin = crate::db::connect_raw(&url).await.unwrap();
        admin
            .batch_execute(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};
                 CREATE TABLE {schema}.login_failures (id bigserial PRIMARY KEY, bucket text NOT NULL, at timestamptz NOT NULL DEFAULT now());"
            ))
            .await
            .unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        let purl = format!("{url}{sep}options=-c%20search_path%3D{schema}");
        Some(crate::db::make_pool(&purl, 2, std::time::Duration::from_secs(5)).unwrap())
    }

    #[tokio::test]
    async fn login_limit_per_account_ip_and_per_ip() {
        let Some(pool) = pool_with_schema("limit").await else { return };
        let conn = crate::db::get(&pool).await.unwrap();
        assert_eq!(retry_after(&conn, "alice", Some("9.9.9.9")).await.unwrap(), None);
        for _ in 0..MAX_FAILURES_PER_ACCOUNT_IP - 1 {
            record_failure(&conn, "alice", Some("9.9.9.9")).await.unwrap();
        }
        assert_eq!(retry_after(&conn, "alice", Some("9.9.9.9")).await.unwrap(), None, "한도 직전");
        record_failure(&conn, "alice", Some("9.9.9.9")).await.unwrap();
        let w = retry_after(&conn, "alice", Some("9.9.9.9")).await.unwrap();
        assert!(matches!(w, Some(s) if s >= 1 && s <= WINDOW_SECONDS + 1), "{w:?}");
        // 같은 계정이라도 다른 IP, 다른 계정·같은 IP(IP 한도 전)는 막히지 않는다
        assert_eq!(retry_after(&conn, "alice", Some("8.8.8.8")).await.unwrap(), None);
        assert_eq!(retry_after(&conn, "other", Some("9.9.9.9")).await.unwrap(), None);
        // 성공하면 계정+IP 기록이 지워진다
        record_success(&conn, "alice", Some("9.9.9.9")).await.unwrap();
        assert_eq!(retry_after(&conn, "alice", Some("9.9.9.9")).await.unwrap(), None);
        // IP 한도: 계정을 바꿔 가며 20번
        for i in 0..MAX_FAILURES_PER_IP {
            record_failure(&conn, &format!("u{i}"), Some("7.7.7.7")).await.unwrap();
        }
        assert!(retry_after(&conn, "brand-new", Some("7.7.7.7")).await.unwrap().is_some());
    }
}
