//! 폴더 단위 접근 판정 (예전 app/authz.py). 마운트로 읽을 수 있다는 사실은 권한이 아니다. 허용 여부는 DSM 이 정한다.
//! 하나라도 확실하지 않으면 거부한다 (fail closed).
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use deadpool_postgres::Pool;
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

use crate::args;
use crate::config::{Settings, Source, HOMES_PHOTO_DIR};
use crate::db::{self, Arg, Db, RowExt};
use crate::dsm::{DsmClient, DsmError, FolderAccess};
use crate::sessions::{AppSession, SessionService};

pub const REFRESH_BATCH: i64 = 12;
pub const DSM_PARALLEL: usize = 12;
const LOCK_STRIPES: usize = 64;
const BACKGROUND_MAX_SECONDS: f64 = 120.0;

/// 판정 중의 결과
enum StoreErr {
    SessionExpired,
    Other(anyhow::Error),
}
impl From<db::DbError> for StoreErr {
    fn from(e: db::DbError) -> Self {
        StoreErr::Other(e.into())
    }
}
impl From<anyhow::Error> for StoreErr {
    fn from(e: anyhow::Error) -> Self {
        StoreErr::Other(e)
    }
}

/// 마지막으로 누군가의 폴더 권한 판정이 바뀐 시각 (유닉스 ms). 이보다 먼저 만든 목록 캐시(월별 장수·폴더 장수·지도)는 버린다.
/// 옮긴 직후처럼 권한을 아직 다 묻지 못했을 때 계산한 "0장"이 몇 분씩 남던 문제를 막는다.
static ACCESS_CHANGED_MS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 마지막 권한 변경 뒤 지난 초
pub fn since_access_change() -> f64 {
    let t = ACCESS_CHANGED_MS.load(std::sync::atomic::Ordering::Relaxed);
    if t == 0 {
        return f64::MAX;
    }
    (now_ms() - t).max(0) as f64 / 1000.0
}

/// 캐시 유효 시간: 원래 ttl 과 "권한이 바뀐 뒤 지난 시간" 중 짧은 쪽
pub fn cache_ttl(ttl: f64) -> f64 {
    ttl.min(since_access_change())
}

pub fn dsm_folder_path(source: &Source, rel: &str) -> String {
    if source.local {
        // 앱 전용 폴더: DSM 경로가 아니라 앱 안 경로 (/@lib/<key>/...). dsm.rs 가 이 앞부분을 보고 DSM 에 묻지 않는다.
        if source.type_ == "homes" && source.owner_of(rel).is_none() {
            return String::new();
        }
        return if rel.is_empty() { source.dsm_path.clone() } else { format!("{}/{rel}", source.dsm_path) };
    }
    if source.type_ == "homes" {
        if source.owner_of(rel).is_some() {
            let parts: Vec<&str> = rel.split('/').collect();
            return format!("/home/{}", parts[1..].join("/"));
        }
        return String::new();
    }
    let mut base = source.dsm_path.clone();
    if source.type_ == "home" {
        if let Some(m) = re!(r"^/homes/[^/]+").find(&base) {
            base = format!("/home{}", &base[m.end()..]);
        }
    }
    if rel.is_empty() {
        base
    } else {
        format!("{base}/{rel}")
    }
}

#[derive(Clone)]
pub struct Authorizer(Arc<Inner>);

struct Inner {
    settings: Arc<Settings>,
    sessions: SessionService,
    dsm: DsmClient,
    pool: Pool,
    sources: HashMap<String, Source>,
    locks: Vec<Mutex<()>>,
    dsm_sem: Arc<Semaphore>,
    bg_running: StdMutex<HashSet<i64>>,
    single_running: StdMutex<HashSet<(i64, i64)>>,
}

pub type OnStale<'a> = Option<&'a (dyn Fn(i64) + Sync + Send)>;

impl Authorizer {
    pub fn new(settings: Arc<Settings>, sessions: SessionService, dsm: DsmClient, pool: Pool) -> Self {
        let sources = settings.sources.iter().map(|s| (s.key.clone(), s.clone())).collect();
        Authorizer(Arc::new(Inner {
            settings,
            sessions,
            dsm,
            pool,
            sources,
            locks: (0..LOCK_STRIPES).map(|_| Mutex::new(())).collect(),
            dsm_sem: Arc::new(Semaphore::new(DSM_PARALLEL)),
            bg_running: StdMutex::new(HashSet::new()),
            single_running: StdMutex::new(HashSet::new()),
        }))
    }

    fn stripe(&self, user_id: i64, folder_id: i64) -> &Mutex<()> {
        let h = (user_id.wrapping_mul(1_000_003) ^ folder_id).unsigned_abs() as usize;
        &self.0.locks[h % LOCK_STRIPES]
    }

    fn eligible(&self, source: Option<&Source>, s: &AppSession) -> bool {
        match source {
            None => false,
            Some(src) if src.dsm_path.is_empty() => false,
            // 시놀로지 폴더는 시놀로지 계정으로 로그인한 사람만 (앱 계정은 앱 전용 폴더만 본다)
            Some(src) if !src.local && s.local => false,
            Some(src) => src.type_ != "home" || src.owner().as_deref() == Some(s.account.as_str()),
        }
    }

    fn owned_or_shared(&self, source: &Source, rel: &str, s: &AppSession) -> bool {
        if source.type_ == "shared" {
            return true;
        }
        source.owner_of(rel).as_deref() == Some(s.account.as_str())
    }

    pub fn candidate(&self, source_key: &str, rel: &str, s: &AppSession) -> bool {
        let src = self.0.sources.get(source_key);
        self.eligible(src, s) && self.owned_or_shared(src.unwrap(), rel, s)
    }

    pub fn eligible_keys(&self, s: &AppSession) -> Vec<String> {
        // 설정 순서를 지킨다
        self.0
            .settings
            .sources
            .iter()
            .filter(|src| self.eligible(Some(src), s))
            .map(|src| src.key.clone())
            .collect()
    }

    // ---------- 요청 단위 판정 ----------

    pub async fn can_read_folder(&self, conn: &Db, s: &AppSession, folder_id: i64) -> bool {
        match self.decide(conn, s, folder_id).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("authz error, denying ({e})");
                false
            }
        }
    }

    pub async fn can_read_asset(&self, conn: &Db, s: &AppSession, asset_id: &str) -> bool {
        let Ok(id) = Uuid::parse_str(asset_id) else { return false };
        let Ok(Some(row)) = conn.q1("SELECT folder_id FROM assets WHERE id = %s", args![id]).await else { return false };
        match row.oi64(0) {
            Some(fid) => self.can_read_folder(conn, s, fid).await,
            None => false,
        }
    }

    async fn folder_row(&self, conn: &Db, folder_id: i64) -> Result<Option<(String, String)>, db::DbError> {
        Ok(conn
            .q1("SELECT source_key, relative_path FROM folders WHERE id = %s", args![folder_id])
            .await?
            .map(|r| (r.s(0), r.s(1))))
    }

    /// DSM 에 묻지 않고 알 수 있으면 Some(bool), DSM 에 물어야 하면 None.
    pub async fn quick_decision(&self, conn: &Db, s: &AppSession, folder_id: i64, on_stale: OnStale<'_>) -> Option<bool> {
        let r: anyhow::Result<Option<bool>> = async {
            let Some((key, rel)) = self.folder_row(conn, folder_id).await? else { return Ok(Some(false)) };
            let src = self.0.sources.get(&key);
            if !self.eligible(src, s) || !self.owned_or_shared(src.unwrap(), &rel, s) {
                return Ok(Some(false));
            }
            let cached = self.cached(conn, s, folder_id).await?;
            if cached.is_none() {
                if let Some(cb) = on_stale {
                    if self.0.settings.authz_allow_stale_seconds > 0.0 {
                        let row = conn
                            .q1(
                                "SELECT allowed, checked_at FROM user_folder_access WHERE user_id = %s AND folder_id = %s",
                                args![s.user_id, folder_id],
                            )
                            .await?;
                        if let Some(row) = row {
                            if row.bool(0) && age_secs(row.ts(1)) < self.0.settings.authz_allow_stale_seconds {
                                cb(folder_id);
                                return Ok(Some(true));
                            }
                        }
                    }
                }
            }
            Ok(cached)
        }
        .await;
        match r {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("authz error, denying ({e})");
                Some(false)
            }
        }
    }

    /// 로그인 직후 이전 판정을 뒤에서 모두 새로 확인한다
    pub fn revalidate_after_login(&self, token: String) {
        let me = self.clone();
        tokio::spawn(async move {
            let s = match db::get(&me.0.pool).await {
                Ok(conn) => me.0.sessions.authenticate(&conn, Some(&token)).await.ok().flatten(),
                Err(_) => None,
            };
            if let Some(s) = s {
                let ttl = me.0.settings.authz_allow_ttl_seconds;
                me.revalidate_in_background(s, Some(ttl), true);
            }
        });
    }

    /// 폴더 하나의 판정을 뒤에서 다시 묻는다 (같은 사용자·폴더는 동시에 하나만)
    pub fn revalidate_folder(&self, s: AppSession, folder_id: i64) {
        let ident = (s.user_id, folder_id);
        {
            let mut g = self.0.single_running.lock().unwrap();
            if g.contains(&ident) {
                return;
            }
            g.insert(ident);
        }
        let me = self.clone();
        tokio::spawn(async move {
            let r: Result<(), StoreErr> = async {
                let row = {
                    let conn = db::get(&me.0.pool).await?;
                    me.folder_row(&conn, folder_id).await?
                };
                let creds = me.0.sessions.credentials(&s);
                let Some((key, rel)) = row else { return Ok(()) };
                let Some(src) = me.0.sources.get(&key) else { return Ok(()) };
                let Some(creds) = creds else { return Ok(()) };
                if !me.owned_or_shared(src, &rel, &s) {
                    return Ok(());
                }
                let outcome = me.0.dsm.check_folder(&creds, &dsm_folder_path(src, &rel)).await.map_err(|e| anyhow::anyhow!(e))?;
                let conn = db::get(&me.0.pool).await?;
                me.store(&conn, &s, folder_id, outcome).await?;
                Ok(())
            }
            .await;
            if let Err(StoreErr::Other(e)) = r {
                tracing::warn!("folder revalidation failed ({e})");
            }
            me.0.single_running.lock().unwrap().remove(&ident);
        });
    }

    /// DSM 에 물어 판정한다. DSM 응답을 기다리는 동안 DB 연결을 잡고 있지 않는다.
    /// 풀이 바쁘면 Err (503), 그 밖의 오류는 거부.
    pub async fn resolve(&self, s: &AppSession, folder_id: i64) -> Result<bool, db::DbError> {
        let _g = self.stripe(s.user_id, folder_id).lock().await;
        let r: Result<bool, StoreErr> = async {
            let row = {
                let conn = db::get(&self.0.pool).await?;
                if let Some(q) = self.quick_decision(&conn, s, folder_id, None).await {
                    return Ok(q);
                }
                self.folder_row(&conn, folder_id).await?
            };
            let Some((key, rel)) = row else { return Ok(false) };
            let Some(creds) = self.0.sessions.credentials(s) else { return Ok(false) };
            let Some(src) = self.0.sources.get(&key) else { return Ok(false) };
            let outcome = self.0.dsm.check_folder(&creds, &dsm_folder_path(src, &rel)).await.map_err(|e| anyhow::anyhow!(e))?;
            let conn = db::get(&self.0.pool).await?;
            Ok(self.store(&conn, s, folder_id, outcome).await?)
        }
        .await;
        match r {
            Ok(v) => Ok(v),
            Err(StoreErr::SessionExpired) => Ok(false),
            Err(StoreErr::Other(e)) => {
                if db::is_pool_timeout(&e) {
                    return Err(db::DbError::PoolTimeout);
                }
                tracing::warn!("authz error, denying ({e})");
                Ok(false)
            }
        }
    }

    async fn decide(&self, conn: &Db, s: &AppSession, folder_id: i64) -> anyhow::Result<bool> {
        let Some((key, rel)) = self.folder_row(conn, folder_id).await? else { return Ok(false) };
        let src = self.0.sources.get(&key);
        if !self.eligible(src, s) || !self.owned_or_shared(src.unwrap(), &rel, s) {
            return Ok(false);
        }
        let src = src.unwrap();
        if let Some(c) = self.cached(conn, s, folder_id).await? {
            return Ok(c);
        }
        let _g = self.stripe(s.user_id, folder_id).lock().await;
        if let Some(c) = self.cached(conn, s, folder_id).await? {
            return Ok(c);
        }
        let Some(creds) = self.0.sessions.credentials(s) else { return Ok(false) };
        let outcome = self.0.dsm.check_folder(&creds, &dsm_folder_path(src, &rel)).await.map_err(|e| anyhow::anyhow!(e))?;
        match self.store(conn, s, folder_id, outcome).await {
            Ok(v) => Ok(v),
            Err(StoreErr::SessionExpired) => Ok(false),
            Err(StoreErr::Other(e)) => Err(e),
        }
    }

    async fn cached(&self, conn: &Db, s: &AppSession, folder_id: i64) -> Result<Option<bool>, db::DbError> {
        let row = conn
            .q1(
                "SELECT allowed, checked_at FROM user_folder_access WHERE user_id = %s AND folder_id = %s",
                args![s.user_id, folder_id],
            )
            .await?;
        if let Some(r) = row {
            let allowed = r.bool(0);
            let ttl = if allowed { self.0.settings.authz_allow_ttl_seconds } else { self.0.settings.authz_deny_ttl_seconds };
            if age_secs(r.ts(1)) < ttl {
                return Ok(Some(allowed));
            }
        }
        Ok(None)
    }

    async fn store(&self, conn: &Db, s: &AppSession, folder_id: i64, outcome: FolderAccess) -> Result<bool, StoreErr> {
        if outcome == FolderAccess::SessionExpired {
            self.0.sessions.revoke(conn, &s.token_hash).await?;
            return Err(StoreErr::SessionExpired);
        }
        let allowed = outcome == FolderAccess::Allowed;
        let row = conn
            .q1(
                "WITH old AS (SELECT allowed, checked_at FROM user_folder_access WHERE user_id = %s AND folder_id = %s) \
                 INSERT INTO user_folder_access (user_id, folder_id, allowed, checked_at) VALUES (%s, %s, %s, now()) \
                 ON CONFLICT (user_id, folder_id) DO UPDATE SET allowed = EXCLUDED.allowed, checked_at = now() \
                 RETURNING (SELECT allowed FROM old), (SELECT checked_at < now() - make_interval(secs => %s::float8) FROM old)",
                args![s.user_id, folder_id, s.user_id, folder_id, allowed, self.0.settings.authz_list_max_stale_seconds],
            )
            .await?;
        // 새로 생겼거나, 값이 바뀌었거나, 목록에서 쓰지 않던(오래된) 판정이 되살아나면 목록 캐시를 버린다
        let changed = match &row {
            Some(r) => r.obool(0) != Some(allowed) || r.obool(1).unwrap_or(false),
            None => true,
        };
        if changed {
            ACCESS_CHANGED_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
        }
        Ok(allowed)
    }

    // ---------- 타임라인 목록용 스냅샷 ----------

    #[allow(clippy::too_many_arguments)]
    async fn stale_folders(
        &self,
        conn: &Db,
        s: &AppSession,
        keys: &[String],
        skip: &[i64],
        limit: i64,
        ttl: Option<f64>,
        newer_than: Option<DateTime<Utc>>,
        only_known: bool,
        window: Option<i64>,
        before: Option<(DateTime<Utc>, Uuid)>,
    ) -> Result<Vec<(i64, String, String)>, db::DbError> {
        let homes: Vec<String> = keys.iter().filter(|k| self.0.sources[*k].type_ == "homes" && !self.0.sources[*k].flat).cloned().collect();
        // 앱 폴더의 개인 폴더(users/<계정>): Photos 단계가 없다
        let flat: Vec<String> = keys.iter().filter(|k| self.0.sources[*k].type_ == "homes" && self.0.sources[*k].flat).cloned().collect();
        let source = if window.filter(|w| *w > 0).is_some() {
            let before_sql = if before.is_some() { "AND (s.effective_time, s.id) < (%(bt)s, %(bid)s) " } else { "" };
            format!(
                "(SELECT r.folder_id, max(r.effective_time) AS newest FROM (SELECT s.folder_id, s.effective_time FROM assets s \
                 WHERE s.status IN ('active', 'processing') {before_sql}\
                 ORDER BY s.effective_time DESC, s.id DESC LIMIT %(w)s) r GROUP BY r.folder_id) n \
                 JOIN folders f ON f.id = n.folder_id "
            )
        } else {
            "folders f CROSS JOIN LATERAL (SELECT max(s.effective_time) AS newest FROM assets s \
             WHERE s.folder_id = f.id AND s.status IN ('active', 'processing')) n "
                .to_string()
        };
        let sql = format!(
            "SELECT f.id, f.source_key, f.relative_path FROM {source}\
             LEFT JOIN user_folder_access a ON a.folder_id = f.id AND a.user_id = %(uid)s \
             WHERE f.source_key = ANY(%(keys)s) AND f.id <> ALL(%(skip)s) AND n.newest IS NOT NULL \
             AND (f.source_key <> ALL(%(homes)s) OR (split_part(f.relative_path, '/', 2) = %(photos)s \
                  AND lower(split_part(f.relative_path, '/', 1)) = %(account)s)) \
             AND (f.source_key <> ALL(%(flat)s) OR (f.relative_path <> '' AND lower(split_part(f.relative_path, '/', 1)) = %(account)s)) \
             AND (a.checked_at IS NULL OR a.checked_at < now() - make_interval(secs => %(ttl)s::float8)) \
             AND (%(newer)s::timestamptz IS NULL OR n.newest >= %(newer)s) \
             AND (NOT %(known)s OR a.checked_at IS NOT NULL) \
             ORDER BY n.newest DESC, f.id LIMIT %(n)s"
        );
        let ttl = ttl.unwrap_or(self.0.settings.authz_list_max_stale_seconds);
        let rows = conn
            .qn(
                &sql,
                vec![
                    ("uid", Arg::from(s.user_id)),
                    ("keys", Arg::from(keys.to_vec())),
                    ("skip", Arg::Arr(skip.iter().map(|x| Arg::Int(*x)).collect())),
                    ("homes", Arg::from(homes)),
                    ("flat", Arg::from(flat)),
                    ("photos", Arg::from(HOMES_PHOTO_DIR)),
                    ("account", Arg::from(s.account.clone())),
                    ("n", Arg::from(limit)),
                    ("newer", Arg::from(newer_than)),
                    ("known", Arg::from(only_known)),
                    ("w", Arg::from(window)),
                    ("bt", Arg::from(before.map(|b| b.0))),
                    ("bid", Arg::from(before.map(|b| b.1))),
                    ("ttl", Arg::from(ttl)),
                ],
            )
            .await?;
        Ok(rows.iter().map(|r| (r.i64(0), r.s(1), r.s(2))).collect())
    }

    /// DSM 에 여러 폴더를 동시에 묻는다
    async fn ask_many(
        &self,
        creds: &crate::dsm::DsmCredentials,
        asks: Vec<(i64, String)>,
    ) -> Vec<(i64, Result<FolderAccess, DsmError>)> {
        let futs = asks.into_iter().map(|(fid, path)| {
            let sem = self.0.dsm_sem.clone();
            let dsm = self.0.dsm.clone();
            let creds = creds.clone();
            async move {
                let _p = sem.acquire_owned().await;
                (fid, dsm.check_folder(&creds, &path).await)
            }
        });
        futures::future::join_all(futs).await
    }

    /// 첫 화면에 사진이 걸린 폴더 중 판정이 없는 것 한 묶음을 DSM 에 물어 저장한다. 처리한 수 (Err(None) = 세션 만료)
    pub async fn refresh_page(
        &self,
        conn: &Db,
        s: &AppSession,
        newer_than: Option<DateTime<Utc>>,
        skip: &mut Vec<i64>,
        window: Option<i64>,
        before: Option<(DateTime<Utc>, Uuid)>,
    ) -> Result<usize, RefreshErr> {
        let keys = self.eligible_keys(s);
        let creds = self.0.sessions.credentials(s);
        let Some(creds) = creds.filter(|_| !keys.is_empty()) else { return Ok(0) };
        let rows = self
            .stale_folders(conn, s, &keys, skip, REFRESH_BATCH, None, newer_than, false, window, before)
            .await
            .map_err(RefreshErr::Db)?;
        let mut asks = Vec::new();
        for (fid, key, rel) in &rows {
            let src = &self.0.sources[key];
            if !self.owned_or_shared(src, rel, s) {
                skip.push(*fid);
                continue;
            }
            asks.push((*fid, dsm_folder_path(src, rel)));
        }
        let mut expired = false;
        for (fid, res) in self.ask_many(&creds, asks).await {
            match res {
                Ok(outcome) => {
                    if !expired {
                        match self.store(conn, s, fid, outcome).await {
                            Ok(_) => {}
                            Err(StoreErr::SessionExpired) => expired = true,
                            Err(StoreErr::Other(e)) => return Err(RefreshErr::Db(db_of(e))),
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("listing check failed, skipping folder ({})", e.kind_name());
                    skip.push(fid);
                }
            }
        }
        if expired {
            return Err(RefreshErr::SessionExpired);
        }
        Ok(rows.len())
    }

    /// 목록에 아직 없는 폴더를 DSM 에 물어 채운다. 모두 채워졌으면 true.
    pub async fn refresh_listing(&self, conn: &Db, s: &AppSession, budget_seconds: f64, background: bool) -> bool {
        if !background {
            return self.refresh_now(conn, s, budget_seconds).await;
        }
        let busy = self.0.bg_running.lock().unwrap().contains(&s.user_id);
        if busy {
            let keys = self.eligible_keys(s);
            if keys.is_empty() {
                return true;
            }
            return match self.stale_folders(conn, s, &keys, &[0], 1, None, None, false, None, None).await {
                Ok(rows) => rows.is_empty(),
                Err(_) => false,
            };
        }
        let r = self.refresh_now(conn, s, budget_seconds).await;
        self.revalidate_in_background(s.clone(), None, false);
        r
    }

    async fn refresh_now(&self, conn: &Db, s: &AppSession, budget_seconds: f64) -> bool {
        let keys = self.eligible_keys(s);
        if keys.is_empty() {
            return true;
        }
        let Some(creds) = self.0.sessions.credentials(s) else { return false };
        let deadline = Instant::now() + Duration::from_secs_f64(budget_seconds.max(0.0));
        let mut skip: Vec<i64> = vec![0];
        loop {
            let rows = match self.stale_folders(conn, s, &keys, &skip, REFRESH_BATCH, None, None, false, None, None).await {
                Ok(r) => r,
                Err(_) => return false,
            };
            if rows.is_empty() {
                return skip.len() == 1;
            }
            let mut asks = Vec::new();
            for (fid, key, rel) in &rows {
                let src = &self.0.sources[key];
                if !self.owned_or_shared(src, rel, s) {
                    skip.push(*fid);
                    continue;
                }
                asks.push((*fid, dsm_folder_path(src, rel)));
            }
            let mut expired = false;
            for (fid, res) in self.ask_many(&creds, asks).await {
                match res {
                    Ok(outcome) => {
                        if !expired {
                            match self.store(conn, s, fid, outcome).await {
                                Ok(_) => {}
                                Err(StoreErr::SessionExpired) => expired = true,
                                Err(StoreErr::Other(_)) => return false,
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!("listing check failed, skipping folder ({})", e.kind_name());
                        skip.push(fid);
                    }
                }
            }
            if expired {
                return false;
            }
            if Instant::now() >= deadline {
                if skip.len() != 1 {
                    return false;
                }
                return match self.stale_folders(conn, s, &keys, &skip, 1, None, None, false, None, None).await {
                    Ok(r) => r.is_empty(),
                    Err(_) => false,
                };
            }
        }
    }

    // ---------- 배경 재확인 ----------

    pub fn revalidate_in_background(&self, s: AppSession, ttl: Option<f64>, only_known: bool) {
        {
            let mut g = self.0.bg_running.lock().unwrap();
            if g.contains(&s.user_id) {
                return;
            }
            g.insert(s.user_id);
        }
        let me = self.clone();
        tokio::spawn(async move {
            let uid = s.user_id;
            if let Err(e) = me.revalidate(&s, ttl, only_known).await {
                tracing::warn!("background revalidation stopped ({e})");
            }
            me.0.bg_running.lock().unwrap().remove(&uid);
        });
    }

    async fn revalidate(&self, s: &AppSession, ttl: Option<f64>, only_known: bool) -> anyhow::Result<()> {
        let keys = self.eligible_keys(s);
        let Some(creds) = self.0.sessions.credentials(s).filter(|_| !keys.is_empty()) else { return Ok(()) };
        let mut skip: Vec<i64> = vec![0];
        let deadline = Instant::now() + Duration::from_secs_f64(BACKGROUND_MAX_SECONDS);
        let ttl = ttl.unwrap_or(self.0.settings.authz_list_ttl_seconds);
        while Instant::now() < deadline {
            let rows = {
                let conn = db::get(&self.0.pool).await?;
                self.stale_folders(&conn, s, &keys, &skip, REFRESH_BATCH, Some(ttl), None, only_known, None, None).await?
            };
            if rows.is_empty() {
                return Ok(());
            }
            let mut asks = Vec::new();
            for (fid, key, rel) in &rows {
                let src = &self.0.sources[key];
                if !self.owned_or_shared(src, rel, s) {
                    skip.push(*fid);
                    continue;
                }
                asks.push((*fid, dsm_folder_path(src, rel)));
            }
            let mut results = Vec::new();
            for (fid, res) in self.ask_many(&creds, asks).await {
                match res {
                    Ok(o) => results.push((fid, o)),
                    Err(e) => {
                        tracing::warn!("background check failed ({})", e.kind_name());
                        skip.push(fid);
                    }
                }
            }
            let conn = db::get(&self.0.pool).await?;
            for (fid, o) in results {
                match self.store(&conn, s, fid, o).await {
                    Ok(_) => {}
                    Err(StoreErr::SessionExpired) => return Ok(()),
                    Err(StoreErr::Other(e)) => return Err(e),
                }
            }
        }
        Ok(())
    }

    pub fn pool(&self) -> &Pool {
        &self.0.pool
    }
}

#[derive(Debug)]
pub enum RefreshErr {
    SessionExpired,
    Db(db::DbError),
}

fn db_of(e: anyhow::Error) -> db::DbError {
    match e.downcast::<db::DbError>() {
        Ok(d) => d,
        Err(e) => db::DbError::Pool(e.to_string()),
    }
}

fn age_secs(t: DateTime<Utc>) -> f64 {
    (Utc::now() - t).num_microseconds().unwrap_or(i64::MAX) as f64 / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(account: &str) -> AppSession {
        AppSession { user_id: 7, account: account.into(), is_admin: false, token_hash: vec![1], sealed_credentials: vec![], local: false }
    }

    fn authz(sources: &str, db_url: &str) -> Authorizer {
        let settings = Arc::new(crate::config::test_settings_sources(sources));
        let sessions = SessionService::new(&settings).unwrap();
        let pool = crate::db::make_pool(db_url, 2, std::time::Duration::from_secs(5)).unwrap();
        Authorizer::new(settings, sessions, DsmClient::Unverified, pool)
    }

    #[test]
    fn candidate_rules_by_source_type() {
        let a = authz(
            "shared:shared:/s=/photo,mine:home:/h=/homes/alice/Photos,all:homes:/hs=/homes",
            "postgres://u@127.0.0.1:1/t",
        );
        let alice = session("alice");
        let other = session("other");
        // shared: 로그인한 누구나 후보 (실제 읽기는 DSM 판정)
        assert!(a.candidate("shared", "any/dir", &alice));
        assert!(a.candidate("shared", "any/dir", &other));
        // home: 그 홈의 주인만
        assert!(a.candidate("mine", "x", &alice));
        assert!(!a.candidate("mine", "x", &other));
        // homes: 첫 폴더가 계정이고 그 아래 Photos 인 것만, 주인만
        assert!(a.candidate("all", "alice/Photos/2020", &alice));
        assert!(!a.candidate("all", "alice/Photos/2020", &other));
        assert!(!a.candidate("all", "alice/Documents", &alice));
        assert!(!a.candidate("all", "other/Photos", &alice));
        // 없는 소스
        assert!(!a.candidate("missing", "x", &alice));
        assert_eq!(a.eligible_keys(&alice), vec!["shared", "mine", "all"]);
        assert_eq!(a.eligible_keys(&other), vec!["shared", "all"]);
    }

    #[test]
    fn hybrid_app_accounts_see_only_library_folders() {
        let settings = Arc::new(crate::config::test_settings_mode(
            "hybrid",
            "photo:shared:/s=/photo,homes:homes:/hs=/homes",
            "/lib",
        ));
        let sessions = SessionService::new(&settings).unwrap();
        let pool = crate::db::make_pool("postgres://u@127.0.0.1:1/t", 1, std::time::Duration::from_secs(1)).unwrap();
        let a = Authorizer::new(settings.clone(), sessions, DsmClient::Unverified, pool);
        let app = AppSession { local: true, ..session("mina") };
        let syn = session("alice");
        // 앱 계정: 앱 전용 폴더만
        assert_eq!(a.eligible_keys(&app), vec!["library-homes"]);
        assert!(!a.candidate("library-homes", "shared/trip", &app));
        assert!(a.candidate("library-homes", "mina/trip", &app));
        assert!(a.candidate("library-homes", "mina", &app));
        assert!(!a.candidate("library-homes", "alice/trip", &app));
        assert!(!a.candidate("photo", "trip", &app));
        assert!(!a.candidate("homes", "mina/Photos/a", &app));
        // 시놀로지 계정: 시놀로지 폴더 + 앱 전용 폴더
        assert_eq!(a.eligible_keys(&syn), vec!["photo", "homes", "library-homes"]);
        assert!(a.candidate("photo", "trip", &syn));
        assert!(a.candidate("library-homes", "alice/trip", &syn));
        assert!(!a.candidate("library-homes", "mina/trip", &syn));
        // 권한 확인에 쓰는 경로: 앱 전용은 /@lib/, 시놀로지는 DSM 경로
        let src = |k: &str| settings.source(k).unwrap();
        assert_eq!(dsm_folder_path(src("library-homes"), "mina/trip"), "/@lib/library-homes/mina/trip");
        assert_eq!(dsm_folder_path(src("library-homes"), ""), "");
        assert_eq!(dsm_folder_path(src("photo"), "trip"), "/photo/trip");
        assert_eq!(dsm_folder_path(src("homes"), "alice/Photos/a"), "/home/Photos/a");
    }

    #[test]
    fn dsm_paths_follow_source_type() {
        let s = crate::config::test_settings_sources("shared:shared:/s=/photo,mine:home:/h=/homes/alice/Photos,all:homes:/hs=/homes");
        let by = |k: &str| s.sources.iter().find(|x| x.key == k).unwrap().clone();
        assert_eq!(dsm_folder_path(&by("shared"), ""), "/photo");
        assert_eq!(dsm_folder_path(&by("shared"), "a/b"), "/photo/a/b");
        assert_eq!(dsm_folder_path(&by("mine"), "a"), "/home/Photos/a");
        assert_eq!(dsm_folder_path(&by("all"), "alice/Photos/a"), "/home/Photos/a");
        assert_eq!(dsm_folder_path(&by("all"), "alice/Documents"), "");
    }

    // ---- quick_decision: 실제 PostgreSQL 이 필요하다 (TEST_DATABASE_URL 이 없으면 건너뛴다)
    #[tokio::test]
    async fn quick_decision_uses_cache_ttl_and_source_rules() {
        let Ok(url) = std::env::var("TEST_DATABASE_URL") else { return };
        let schema = "authz_quick";
        let admin = crate::db::connect_raw(&url).await.unwrap();
        admin
            .batch_execute(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};
                 CREATE TABLE {schema}.folders (id bigint PRIMARY KEY, source_key text NOT NULL, relative_path text NOT NULL);
                 CREATE TABLE {schema}.user_folder_access (user_id bigint NOT NULL, folder_id bigint NOT NULL, allowed boolean NOT NULL, checked_at timestamptz NOT NULL, PRIMARY KEY (user_id, folder_id));
                 INSERT INTO {schema}.folders VALUES (1,'shared','a'),(2,'shared','b'),(3,'shared','c'),(4,'mine','x'),(5,'shared','d');
                 INSERT INTO {schema}.user_folder_access VALUES
                   (7,1,true, now()),
                   (7,2,false, now()),
                   (7,3,true, now() - interval '30 days'),
                   (7,4,true, now());"
            ))
            .await
            .unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        let purl = format!("{url}{sep}options=-c%20search_path%3D{schema}");
        let a = authz("shared:shared:/s=/photo,mine:home:/h=/homes/alice/Photos", &purl);
        let pool = crate::db::make_pool(&purl, 2, std::time::Duration::from_secs(5)).unwrap();
        let conn = crate::db::get(&pool).await.unwrap();
        let me = session("alice");
        assert_eq!(a.quick_decision(&conn, &me, 1, None).await, Some(true), "신선한 허용");
        assert_eq!(a.quick_decision(&conn, &me, 2, None).await, Some(false), "신선한 거부");
        assert_eq!(a.quick_decision(&conn, &me, 3, None).await, None, "오래된 판정은 DSM 에 다시 물어야 한다");
        assert_eq!(a.quick_decision(&conn, &me, 5, None).await, None, "기록이 없으면 DSM 에 물어야 한다");
        assert_eq!(a.quick_decision(&conn, &me, 99, None).await, Some(false), "없는 폴더는 거부");
        // 남의 home 소스는 캐시가 허용이어도 거부
        assert_eq!(a.quick_decision(&conn, &session("other"), 4, None).await, Some(false));
        assert_eq!(a.quick_decision(&conn, &me, 4, None).await, Some(true));
    }
}
