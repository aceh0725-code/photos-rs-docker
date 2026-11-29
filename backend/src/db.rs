//! PostgreSQL 접근 계층.
//!
//! 예전 파이썬(psycopg) 코드의 SQL 을 거의 그대로 옮길 수 있도록 `%s` / `%(name)s` 자리표시자를 받아 `$n` 으로 바꾼다.
//! 값은 `Arg` 로 넘기며, psycopg 처럼 정수·실수·불·UUID·시각은 형식을 정해 보내고 문자열·NULL 은 서버가 문맥으로 정하게 한다.
//! 읽을 때는 `Val` 이 어떤 열 형식이든 받아서 필요한 Rust 형식으로 바꿔 준다.
use std::collections::HashMap;
use std::error::Error as StdError;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::{BufMut, BytesMut};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use postgres_types::{FromSql, IsNull, Kind, ToSql, Type};
use tokio_postgres::{NoTls, Row};
use uuid::Uuid;

type BoxErr = Box<dyn StdError + Sync + Send>;

// ---------------------------------------------------------------- 오류

#[derive(Debug)]
pub enum DbError {
    Pg(tokio_postgres::Error),
    PoolTimeout,
    Pool(String),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // "db error" 만으로는 까닭을 알 수 없어서 서버가 준 코드·메시지를 붙인다 (0.57.2)
            DbError::Pg(e) => match e.as_db_error() {
                Some(d) => write!(f, "db error {}: {}", d.code().code(), d.message()),
                None => write!(f, "{e}"),
            },
            DbError::PoolTimeout => write!(f, "pool timeout"),
            DbError::Pool(e) => write!(f, "pool: {e}"),
        }
    }
}
impl StdError for DbError {}

impl From<tokio_postgres::Error> for DbError {
    fn from(e: tokio_postgres::Error) -> Self {
        DbError::Pg(e)
    }
}

impl DbError {
    /// SQLSTATE (예: 57014 = query_canceled, 23505 = unique_violation)
    pub fn sqlstate(&self) -> Option<&str> {
        match self {
            DbError::Pg(e) => e.code().map(|c| c.code()),
            _ => None,
        }
    }
    pub fn is_query_canceled(&self) -> bool {
        self.sqlstate() == Some("57014")
    }
    pub fn is_unique_violation(&self) -> bool {
        self.sqlstate() == Some("23505")
    }
}

/// anyhow 오류 안의 DB 오류를 찾는다
pub fn db_err(e: &anyhow::Error) -> Option<&DbError> {
    e.chain().find_map(|c| c.downcast_ref::<DbError>())
}
pub fn is_query_canceled(e: &anyhow::Error) -> bool {
    db_err(e).map(|d| d.is_query_canceled()).unwrap_or(false)
}
pub fn is_unique_violation(e: &anyhow::Error) -> bool {
    db_err(e).map(|d| d.is_unique_violation()).unwrap_or(false)
}
pub fn is_pool_timeout(e: &anyhow::Error) -> bool {
    matches!(db_err(e), Some(DbError::PoolTimeout))
}

mod value;
pub use value::*;

// ---------------------------------------------------------------- SQL 변환

/// psycopg 형식(%s, %(name)s, %%)을 $n 으로 바꾼다. 이름 붙은 자리표시자는 이름 순서 목록도 돌려준다.
pub fn convert_sql(sql: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(sql.len() + 16);
    let mut names: Vec<String> = Vec::new();
    let mut n = 0usize;
    let b = sql.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'%' && i + 1 < b.len() {
            let d = b[i + 1];
            if d == b'%' {
                out.push('%');
                i += 2;
                continue;
            }
            if d == b's' {
                n += 1;
                out.push_str(&format!("${n}"));
                i += 2;
                continue;
            }
            if d == b'(' {
                if let Some(end) = sql[i + 2..].find(")s") {
                    let name = &sql[i + 2..i + 2 + end];
                    let idx = match names.iter().position(|x| x == name) {
                        Some(p) => p + 1,
                        None => {
                            names.push(name.to_string());
                            names.len()
                        }
                    };
                    out.push_str(&format!("${idx}"));
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        // UTF-8 안전하게 한 글자 복사
        let ch_len = utf8_len(c);
        out.push_str(&sql[i..i + ch_len]);
        i += ch_len;
    }
    (out, names)
}

fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >= 0xF0 {
        4
    } else if b >= 0xE0 {
        3
    } else {
        2
    }
}

// ---------------------------------------------------------------- 진단 (요청별 DB 시간)

#[derive(Default, Debug, Clone)]
pub struct Metrics {
    pub db_ms: f64,
    pub db_queries: u64,
    pub pool_wait_ms: f64,
}

tokio::task_local! {
    pub static DIAG: Option<Arc<Mutex<Metrics>>>;
}

fn diag_add(f: impl FnOnce(&mut Metrics)) {
    let _ = DIAG.try_with(|m| {
        if let Some(m) = m {
            if let Ok(mut g) = m.lock() {
                f(&mut g);
            }
        }
    });
}

// ---------------------------------------------------------------- 연결

pub fn make_pool(url: &str, max_size: usize, wait: Duration) -> anyhow::Result<Pool> {
    let cfg: tokio_postgres::Config = url.parse()?;
    let mgr = Manager::from_config(cfg, NoTls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
    let pool = Pool::builder(mgr)
        .max_size(max_size)
        .wait_timeout(Some(wait))
        .create_timeout(Some(Duration::from_secs(10)))
        .recycle_timeout(Some(Duration::from_secs(5)))
        .runtime(deadpool_postgres::Runtime::Tokio1)
        .build()?;
    Ok(pool)
}

/// 풀에서 빌린 연결. psycopg 의 autocommit 연결처럼 쓰고, begin/commit 은 겹치면 SAVEPOINT 가 된다.
pub struct Db {
    client: Option<deadpool_postgres::Object>,
    depth: u32,
    /// BEGIN 을 보낸 뒤 COMMIT/ROLLBACK 이 끝났다고 확인하기 전까지 true. 그 사이에 버려지면(요청 취소 등)
    /// Drop 이 되돌린 뒤에 풀에 돌려준다. BEGIN 을 보내기 **전에** 켜고, 끝을 확인한 **뒤에** 끈다.
    open: std::sync::atomic::AtomicBool,
}

pub async fn get(pool: &Pool) -> Result<Db, DbError> {
    let started = Instant::now();
    let obj = pool.get().await.map_err(|e| match e {
        deadpool_postgres::PoolError::Timeout(_) => DbError::PoolTimeout,
        deadpool_postgres::PoolError::Backend(e) => DbError::Pg(e),
        other => DbError::Pool(other.to_string()),
    })?;
    diag_add(|m| m.pool_wait_ms += started.elapsed().as_secs_f64() * 1000.0);
    Ok(Db { client: Some(obj), depth: 0, open: std::sync::atomic::AtomicBool::new(false) })
}

impl Drop for Db {
    fn drop(&mut self) {
        if self.depth > 0 || self.is_open() {
            // 트랜잭션 도중에 버려졌다 (요청 취소 등): 풀에 돌려주기 전에 되돌린다
            if let Some(client) = self.client.take() {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        if client.batch_execute("ROLLBACK").await.is_err() {
                            let _ = deadpool_postgres::Object::take(client);
                        }
                    });
                } else {
                    let _ = deadpool_postgres::Object::take(client);
                }
            }
        }
    }
}

impl Db {
    fn is_open(&self) -> bool {
        self.open.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn set_open(&self, v: bool) {
        self.open.store(v, std::sync::atomic::Ordering::SeqCst);
    }
    fn c(&self) -> &deadpool_postgres::Object {
        self.client.as_ref().expect("db client")
    }

    async fn run(&self, sql: &str, args: &[Arg]) -> Result<Vec<Row>, DbError> {
        let (pg_sql, _) = convert_sql(sql);
        self.run_raw(&pg_sql, args).await
    }

    /// 서버 기본은 synchronous_commit=off (느린 NAS 디스크에서 로그인·목록이 막히지 않게).
    /// 다시 만들 수 없는 기록(앨범·공유 링크·즐겨찾기·태그·메타 교정·사용자)을 쓰는 문장만 디스크에 확실히 기록한 뒤 답한다.
    /// 트랜잭션 밖이면 이 문장 하나를 BEGIN/COMMIT 으로 감싸고, 안이면 그 트랜잭션 전체에 적용한다.
    async fn durable_begin(&self, sql: &str) -> Result<bool, DbError> {
        if !durable_sql(sql) {
            return Ok(false);
        }
        if self.depth == 0 {
            self.set_open(true);
            self.c().batch_execute("BEGIN; SET LOCAL synchronous_commit = on").await?;
            Ok(true)
        } else {
            self.c().batch_execute("SET LOCAL synchronous_commit = on").await?;
            Ok(false)
        }
    }
    async fn durable_end(&self, wrapped: bool, ok: bool) -> Result<(), DbError> {
        if wrapped {
            self.c().batch_execute(if ok { "COMMIT" } else { "ROLLBACK" }).await?;
            self.set_open(false);
        }
        Ok(())
    }

    async fn run_raw(&self, pg_sql: &str, args: &[Arg]) -> Result<Vec<Row>, DbError> {
        let wrapped = self.durable_begin(pg_sql).await?;
        let r = self.run_raw0(pg_sql, args).await;
        self.durable_end(wrapped, r.is_ok()).await?;
        r
    }
    async fn run_raw0(&self, pg_sql: &str, args: &[Arg]) -> Result<Vec<Row>, DbError> {
        let started = Instant::now();
        let types: Vec<Type> = args.iter().map(|a| a.declared_type()).collect();
        let stmt = self.c().prepare_typed_cached(pg_sql, &types).await?;
        let params: Vec<&(dyn ToSql + Sync)> = args.iter().map(|a| a as &(dyn ToSql + Sync)).collect();
        let r = self.c().query(&stmt, &params).await;
        diag_add(|m| {
            m.db_ms += started.elapsed().as_secs_f64() * 1000.0;
            m.db_queries += 1;
        });
        Ok(r?)
    }

    /// 여러 행
    pub async fn q(&self, sql: &str, args: Vec<Arg>) -> Result<Vec<Row>, DbError> {
        self.run(sql, &args).await
    }
    /// 한 행 (없으면 None)
    pub async fn q1(&self, sql: &str, args: Vec<Arg>) -> Result<Option<Row>, DbError> {
        Ok(self.run(sql, &args).await?.into_iter().next())
    }
    /// 실행 (영향받은 행 수를 알 수 없으므로 돌려준 행 수)
    pub async fn exec(&self, sql: &str, args: Vec<Arg>) -> Result<usize, DbError> {
        let wrapped = self.durable_begin(sql).await?;
        let r = self.exec0(sql, args).await;
        self.durable_end(wrapped, r.is_ok()).await?;
        r
    }
    async fn exec0(&self, sql: &str, args: Vec<Arg>) -> Result<usize, DbError> {
        if args.is_empty() && !sql.contains('%') {
            let started = Instant::now();
            let n = self.c().execute(sql, &[]).await?;
            diag_add(|m| {
                m.db_ms += started.elapsed().as_secs_f64() * 1000.0;
                m.db_queries += 1;
            });
            return Ok(n as usize);
        }
        let (pg_sql, _) = convert_sql(sql);
        let started = Instant::now();
        let types: Vec<Type> = args.iter().map(|a| a.declared_type()).collect();
        let stmt = self.c().prepare_typed_cached(&pg_sql, &types).await?;
        let params: Vec<&(dyn ToSql + Sync)> = args.iter().map(|a| a as &(dyn ToSql + Sync)).collect();
        let n = self.c().execute(&stmt, &params).await;
        diag_add(|m| {
            m.db_ms += started.elapsed().as_secs_f64() * 1000.0;
            m.db_queries += 1;
        });
        Ok(n? as usize)
    }
    /// %(name)s 형식
    pub async fn qn(&self, sql: &str, named: Vec<(&str, Arg)>) -> Result<Vec<Row>, DbError> {
        let (pg_sql, names) = convert_sql(sql);
        let map: HashMap<&str, Arg> = named.into_iter().collect();
        let mut args = Vec::with_capacity(names.len());
        for n in &names {
            args.push(map.get(n.as_str()).cloned().unwrap_or(Arg::Null));
        }
        self.run_raw(&pg_sql, &args).await
    }
    pub async fn qn1(&self, sql: &str, named: Vec<(&str, Arg)>) -> Result<Option<Row>, DbError> {
        Ok(self.qn(sql, named).await?.into_iter().next())
    }
    /// 여러 문장 (마이그레이션 등)
    pub async fn batch(&self, sql: &str) -> Result<(), DbError> {
        self.c().batch_execute(sql).await?;
        Ok(())
    }

    pub async fn begin(&mut self) -> Result<(), DbError> {
        if self.depth == 0 {
            self.set_open(true);
            self.c().batch_execute("BEGIN").await?;
        } else {
            self.c().batch_execute(&format!("SAVEPOINT sp{}", self.depth)).await?;
        }
        self.depth += 1;
        Ok(())
    }
    pub async fn commit(&mut self) -> Result<(), DbError> {
        if self.depth == 0 {
            return Ok(());
        }
        self.depth -= 1;
        if self.depth == 0 {
            self.c().batch_execute("COMMIT").await?;
            self.set_open(false);
        } else {
            self.c().batch_execute(&format!("RELEASE SAVEPOINT sp{}", self.depth)).await?;
        }
        Ok(())
    }
    pub async fn rollback(&mut self) -> Result<(), DbError> {
        if self.depth == 0 {
            // COMMIT 이 실패하는 등으로 끝을 확인하지 못한 트랜잭션이 남았으면 여기서 정리한다
            if self.is_open() {
                self.c().batch_execute("ROLLBACK").await?;
                self.set_open(false);
            }
            return Ok(());
        }
        self.depth -= 1;
        if self.depth == 0 {
            self.c().batch_execute("ROLLBACK").await?;
            self.set_open(false);
        } else {
            let d = self.depth;
            self.c().batch_execute(&format!("ROLLBACK TO SAVEPOINT sp{d}; RELEASE SAVEPOINT sp{d}")).await?;
        }
        Ok(())
    }
    pub fn in_tx(&self) -> bool {
        self.depth > 0 || self.is_open()
    }
}

/// `tx!(db, { ... })` : 블록을 트랜잭션(겹치면 SAVEPOINT) 안에서 실행한다. 블록이 Err 를 돌려주면 되돌린다.
#[macro_export]
macro_rules! tx {
    ($db:expr, $body:block) => {{
        $db.begin().await?;
        let __r: anyhow::Result<_> = async { $body }.await;
        match __r {
            Ok(v) => {
                $db.commit().await?;
                Ok::<_, anyhow::Error>(v)
            }
            Err(e) => {
                let _ = $db.rollback().await;
                Err::<_, anyhow::Error>(e)
            }
        }
    }};
}

// ---------------------------------------------------------------- 마이그레이션

pub const MIGRATION_LOCK_ID: i64 = 7_301_001;

pub fn migrations_dir() -> std::path::PathBuf {
    if let Ok(d) = std::env::var("MIGRATIONS_DIR") {
        return d.into();
    }
    for c in ["/srv/migrations", "migrations", "backend/migrations"] {
        let p = std::path::Path::new(c);
        if p.is_dir() {
            return p.to_path_buf();
        }
    }
    "/srv/migrations".into()
}

pub async fn connect_raw(url: &str) -> Result<tokio_postgres::Client, tokio_postgres::Error> {
    let (client, conn) = tokio_postgres::connect(url, NoTls).await?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    Ok(client)
}

/// LISTEN 전용 연결. 알림 (채널, payload) 를 받는 수신기를 돌려준다. 연결이 끊기면 수신기가 닫힌다 (recv() == None).
pub async fn listen(
    url: &str,
    channels: &[&str],
) -> Result<(tokio_postgres::Client, tokio::sync::mpsc::UnboundedReceiver<(String, String)>), tokio_postgres::Error> {
    use futures::StreamExt;
    let (client, mut conn) = tokio_postgres::connect(url, NoTls).await?;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut stream = futures::stream::poll_fn(move |cx| conn.poll_message(cx));
        while let Some(m) = stream.next().await {
            match m {
                Ok(tokio_postgres::AsyncMessage::Notification(n)) => {
                    if tx.send((n.channel().to_string(), n.payload().to_string())).is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
    for ch in channels {
        client.batch_execute(&format!("LISTEN {ch}")).await?;
    }
    Ok((client, rx))
}

pub async fn migrate(client: &tokio_postgres::Client) -> anyhow::Result<Vec<String>> {
    let mut applied = Vec::new();
    client.execute("SELECT pg_advisory_lock($1)", &[&MIGRATION_LOCK_ID]).await?;
    let res: anyhow::Result<()> = async {
        client
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS schema_migrations (version text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())",
            )
            .await?;
        let done: std::collections::HashSet<String> =
            client.query("SELECT version FROM schema_migrations", &[]).await?.iter().map(|r| r.get::<_, String>(0)).collect();
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(migrations_dir())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|x| x == "sql").unwrap_or(false))
            .collect();
        files.sort();
        for path in files {
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            if done.contains(&stem) {
                continue;
            }
            let sql = std::fs::read_to_string(&path)?;
            client.batch_execute("BEGIN").await?;
            let r = async {
                client.batch_execute(&sql).await?;
                client.execute("INSERT INTO schema_migrations (version) VALUES ($1)", &[&stem]).await?;
                Ok::<_, tokio_postgres::Error>(())
            }
            .await;
            match r {
                Ok(()) => client.batch_execute("COMMIT").await?,
                Err(e) => {
                    let _ = client.batch_execute("ROLLBACK").await;
                    return Err(anyhow::anyhow!("migration {stem} failed: {e}"));
                }
            }
            applied.push(stem);
        }
        Ok(())
    }
    .await;
    let _ = client.execute("SELECT pg_advisory_unlock($1)", &[&MIGRATION_LOCK_ID]).await;
    res?;
    Ok(applied)
}

/// 프로세스 시작 시 마이그레이션을 적용한다. DB 가 아직 준비되지 않았으면 잠시 기다린다.
pub async fn ensure_schema(url: &str) -> anyhow::Result<Vec<String>> {
    let attempts = 300; // 약 10분: db 가 처음 만들어지거나 복구되는 동안 기다린다 (compose 는 db 상태 확인 없이 같이 띄운다)
    for attempt in 1..=attempts {
        match connect_raw(url).await {
            Ok(client) => {
                let applied = migrate(&client).await?;
                if !applied.is_empty() {
                    tracing::info!("migrations applied: {}", applied.join(", "));
                }
                return Ok(applied);
            }
            Err(e) => {
                if attempt == attempts {
                    return Err(e.into());
                }
                let (code, msg) = match e.as_db_error() {
                    Some(d) => (d.code().code().to_string(), d.message().to_string()),
                    None => (String::new(), e.to_string()),
                };
                if code == "28P01" {
                    // 다른 설치에서 pgdata 를 옮겨 왔는데 secrets/postgres_password 는 새로 만들어진 경우 등
                    tracing::error!(
                        "database password rejected ({msg}): secrets/postgres_password does not match the password stored in pgdata. \
                         If you moved pgdata from another install, restart the db container (it syncs the password on start) \
                         or copy that install's secrets/postgres_password here. Retrying in 2s"
                    );
                } else {
                    tracing::warn!("database not ready ({msg}{}); retrying in 2s", if code.is_empty() { String::new() } else { format!(", SQLSTATE {code}") });
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
    Ok(vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conv() {
        let (s, n) = convert_sql("a = %s AND b LIKE 'x%%' AND c = %(k)s OR d = %(k)s AND e = %(j)s");
        assert_eq!(s, "a = $1 AND b LIKE 'x%' AND c = $1 OR d = $1 AND e = $2");
        assert_eq!(n, vec!["k", "j"]);
    }
    #[test]
    fn numeric_roundtrip() {
        for s in ["0", "1", "-12.5", "12345.678", "0.0001", "100000000"] {
            let mut b = BytesMut::new();
            encode_numeric(s, &mut b).unwrap();
            let d = decode_numeric(&b).unwrap();
            assert_eq!(d.parse::<f64>().unwrap(), s.parse::<f64>().unwrap(), "{s} -> {d}");
        }
    }

    // ------------------------------------------------ 트랜잭션 취소 안전성 (실제 PostgreSQL 이 필요하다)
    // TEST_DATABASE_URL 이 없으면 건너뛴다. 테스트마다 따로 스키마를 만들고 그 안의 albums 표를 쓴다 (durable_sql 이 걸리는 이름).

    async fn setup(name: &str) -> Option<(Pool, tokio_postgres::Client, String)> {
        let url = std::env::var("TEST_DATABASE_URL").ok()?;
        let schema = format!("dbtx_{name}");
        let admin = connect_raw(&url).await.unwrap();
        admin
            .batch_execute(&format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema};
                 CREATE TABLE {schema}.albums (id serial PRIMARY KEY, name text NOT NULL);
                 CREATE FUNCTION {schema}.slow_commit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_sleep(0.6); RETURN NULL; END $$;"
            ))
            .await
            .unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        let purl = format!("{url}{sep}options=-c%20search_path%3D{schema}");
        // 연결 하나짜리 풀: 버려진 연결이 다음 요청에 그대로 다시 쓰인다
        let pool = make_pool(&purl, 1, Duration::from_secs(5)).unwrap();
        Some((pool, admin, schema))
    }

    /// 다른 연결에서 본 행 수 (커밋된 것만 보인다)
    async fn committed(admin: &tokio_postgres::Client, schema: &str) -> i64 {
        admin.query_one(&format!("SELECT count(*) FROM {schema}.albums"), &[]).await.unwrap().get(0)
    }

    /// 풀의 그 연결이 깨끗한지: autocommit 으로 쓴 행이 다른 연결에서 바로 보여야 한다 (트랜잭션 안에 갇혀 있으면 안 보인다)
    async fn clean(pool: &Pool, admin: &tokio_postgres::Client, schema: &str) {
        let before = committed(admin, schema).await;
        let db = get(pool).await.unwrap();
        assert!(!db.in_tx());
        db.exec("INSERT INTO albums (name) VALUES ('probe')", vec![]).await.unwrap();
        drop(db);
        assert_eq!(committed(admin, schema).await, before + 1, "connection was returned inside an open transaction");
        let st: String = admin
            .query_one(&format!("SELECT coalesce(string_agg(state, ','), '') FROM pg_stat_activity WHERE query LIKE '%%probe%%' AND pid <> pg_backend_pid() AND state LIKE 'idle in transaction%%'"), &[])
            .await
            .unwrap()
            .get(0);
        assert_eq!(st, "", "idle in transaction left");
    }

    const SLOW_INSERT: &str = "INSERT INTO albums (name) SELECT 'slow' FROM pg_sleep(0.6)";

    /// durable 쓰기(트랜잭션 밖, 자동으로 BEGIN/COMMIT 으로 감쌈) 도중 요청 취소
    #[tokio::test]
    async fn cancel_durable_insert() {
        let Some((pool, admin, schema)) = setup("cancel_durable").await else { return };
        let db = get(&pool).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(150), db.exec(SLOW_INSERT, vec![])).await.is_err());
        drop(db);
        assert_eq!(committed(&admin, &schema).await, 0);
        clean(&pool, &admin, &schema).await;
    }

    /// BEGIN 뒤 INSERT 도중 요청 취소
    #[tokio::test]
    async fn cancel_insert_in_tx() {
        let Some((pool, admin, schema)) = setup("cancel_tx").await else { return };
        let mut db = get(&pool).await.unwrap();
        db.begin().await.unwrap();
        db.exec("INSERT INTO albums (name) VALUES ('a')", vec![]).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(150), db.exec(SLOW_INSERT, vec![])).await.is_err());
        drop(db);
        assert_eq!(committed(&admin, &schema).await, 0, "half-done transaction must roll back");
        clean(&pool, &admin, &schema).await;
    }

    /// BEGIN 자체가 끝나기 전에 취소 (BEGIN 은 보냈지만 depth 를 올리기 전)
    #[tokio::test]
    async fn cancel_during_begin() {
        let Some((pool, admin, schema)) = setup("cancel_begin").await else { return };
        for _ in 0..20 {
            let mut db = get(&pool).await.unwrap();
            let _ = tokio::time::timeout(Duration::ZERO, db.begin()).await;
            drop(db);
        }
        clean(&pool, &admin, &schema).await;
    }

    /// COMMIT 도중 요청 취소 (지연 트리거로 COMMIT 을 0.6초 걸리게 한다)
    #[tokio::test]
    async fn cancel_during_commit() {
        let Some((pool, admin, schema)) = setup("cancel_commit").await else { return };
        admin
            .batch_execute(&format!(
                "CREATE CONSTRAINT TRIGGER slow AFTER INSERT ON {schema}.albums DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.name = 'deferred') EXECUTE FUNCTION {schema}.slow_commit()"
            ))
            .await
            .unwrap();
        let mut db = get(&pool).await.unwrap();
        db.begin().await.unwrap();
        db.exec("INSERT INTO albums (name) VALUES ('deferred')", vec![]).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(150), db.commit()).await.is_err());
        drop(db);
        // 연결이 풀에 돌아올 때까지 (서버의 COMMIT 과 Drop 의 ROLLBACK 이 끝날 때까지) 기다린다
        drop(get(&pool).await.unwrap());
        // COMMIT 이 서버에 닿았으면 커밋되고, 아니면 되돌려진다. 어느 쪽이든 연결은 깨끗해야 한다
        let n = committed(&admin, &schema).await;
        assert!(n <= 1);
        clean(&pool, &admin, &schema).await;
    }

    /// 겹친 트랜잭션: 안쪽만 되돌리고 바깥은 커밋. durable 쓰기는 바깥 트랜잭션 전체를 synchronous_commit=on 으로
    #[tokio::test]
    async fn nested_transactions() {
        let Some((pool, admin, schema)) = setup("nested").await else { return };
        let mut db = get(&pool).await.unwrap();
        let base: String = db.q1("SHOW synchronous_commit", vec![]).await.unwrap().unwrap().get(0);
        db.batch("SET synchronous_commit = off").await.unwrap();
        db.begin().await.unwrap();
        db.exec("INSERT INTO albums (name) VALUES ('outer')", vec![]).await.unwrap();
        let sc: String = db.q1("SHOW synchronous_commit", vec![]).await.unwrap().unwrap().get(0);
        assert_eq!(sc, "on", "durable write inside tx turns it on for the tx");
        db.begin().await.unwrap();
        db.exec("INSERT INTO albums (name) VALUES ('inner')", vec![]).await.unwrap();
        db.rollback().await.unwrap();
        assert!(db.in_tx());
        db.commit().await.unwrap();
        assert!(!db.in_tx());
        let sc: String = db.q1("SHOW synchronous_commit", vec![]).await.unwrap().unwrap().get(0);
        assert_eq!(sc, "off", "SET LOCAL ends with the transaction");
        db.batch(&format!("SET synchronous_commit = {base}")).await.unwrap();
        drop(db);
        let names: Vec<String> = admin.query(&format!("SELECT name FROM {schema}.albums ORDER BY id"), &[]).await.unwrap().iter().map(|r| r.get(0)).collect();
        assert_eq!(names, vec!["outer"]);
        clean(&pool, &admin, &schema).await;
    }

    /// DB 오류 뒤 같은 연결을 다시 쓴다 (트랜잭션 안 오류, durable 쓰기 오류)
    #[tokio::test]
    async fn reuse_after_error() {
        let Some((pool, admin, schema)) = setup("err").await else { return };
        // durable 쓰기가 NOT NULL 로 실패: 감싼 BEGIN 은 ROLLBACK 으로 닫혀야 한다
        let db = get(&pool).await.unwrap();
        assert!(db.exec("INSERT INTO albums (name) VALUES (NULL)", vec![]).await.is_err());
        assert!(!db.in_tx());
        db.exec("INSERT INTO albums (name) VALUES ('after')", vec![]).await.unwrap();
        drop(db);
        assert_eq!(committed(&admin, &schema).await, 1);
        // 트랜잭션 안에서 오류가 난 뒤 되돌리지 않고 버림
        let mut db = get(&pool).await.unwrap();
        db.begin().await.unwrap();
        assert!(db.exec("SELECT * FROM no_such_table", vec![]).await.is_err());
        drop(db);
        clean(&pool, &admin, &schema).await;
        // 같은 연결로 평범한 조회
        let db = get(&pool).await.unwrap();
        let one: i32 = db.q1("SELECT 1", vec![]).await.unwrap().unwrap().get(0);
        assert_eq!(one, 1);
    }

    #[test]
    fn durable_sql_forms() {
        for s in [
            "INSERT INTO albums (name) VALUES (%s)",
            "  update album_assets SET x = 1",
            "DELETE FROM favorites WHERE id = %s",
            "WITH RECURSIVE sc AS (SELECT 1), sub AS (SELECT 2) INSERT INTO album_assets (album_id) SELECT 1",
            "-- 주석\nINSERT INTO share_links (a) VALUES (1)",
            "/* x */ UPDATE users SET a = 1",
            "INSERT INTO public.tags (name) VALUES ('a')",
            "INSERT INTO \"albums\" (name) VALUES ('a')",
            "UPDATE ONLY meta_overrides SET a = 1",
            "DELETE FROM asset_tags",
            "INSERT INTO\n  album_members (a) VALUES (1)",
        ] {
            assert!(durable_sql(s), "{s}");
        }
        for s in [
            "SELECT * FROM albums",
            "INSERT INTO jobs (a) VALUES (1)",
            "UPDATE derivatives SET a = 1",
            "INSERT INTO albums_cache (a) VALUES (1)",
            "UPDATE tags_view_x SET a = 1",
            "INSERT INTO maintenance_runs (task) VALUES ('a') ON CONFLICT (task) DO UPDATE SET last_started_at = now()",
        ] {
            assert!(!durable_sql(s), "{s}");
        }
    }
}
