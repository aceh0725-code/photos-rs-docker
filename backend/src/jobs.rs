//! Postgres 기반 작업 큐 (예전 app/jobs.py).
//! 같은 dedupe_key 의 작업은 하나만 존재한다. claim 은 FOR UPDATE SKIP LOCKED + lease, 보고는 claim_seq 로 fencing 한다.
use serde_json::Value as J;

use crate::args;
use crate::db::{Arg, Db, DbError, RowExt};

pub const JOB_CHANNEL: &str = "job_ready";
pub const MAX_BACKOFF_SECONDS: i64 = 3600;
pub const ERROR_SUMMARY_MAX: usize = 500;
pub const INTERACTIVE_PRIORITY: i64 = 10;

#[derive(Debug, Clone)]
pub struct Job {
    pub id: i64,
    pub job_type: String,
    pub dedupe_key: String,
    pub payload: J,
    pub attempt_count: i64,
    pub claim_seq: i64,
    /// 우선순위 (INTERACTIVE_PRIORITY 이상이면 화면이 기다리는 작업)
    pub priority: i64,
}

impl Job {
    pub fn p_str(&self, k: &str) -> Option<String> {
        match self.payload.get(k) {
            Some(J::String(s)) => Some(s.clone()),
            Some(J::Null) | None => None,
            Some(other) => Some(other.to_string()),
        }
    }
}

#[derive(Clone)]
pub struct Enq {
    pub priority: i64,
    pub delay_seconds: f64,
    pub requeue_running: bool,
    pub age_ms: f64,
    pub notify: bool,
    pub sort_time: Option<chrono::DateTime<chrono::Utc>>,
}

impl Default for Enq {
    fn default() -> Self {
        Enq { priority: 0, delay_seconds: 0.0, requeue_running: true, age_ms: 0.0, notify: true, sort_time: None }
    }
}

pub async fn enqueue(conn: &Db, job_type: &str, dedupe_key: &str, payload: J, o: Enq) -> Result<i64, DbError> {
    let payload = if payload.is_null() { J::Object(Default::default()) } else { payload };
    let row = conn
        .qn1(
            "INSERT INTO jobs (job_type, dedupe_key, payload, priority, next_attempt_at, requested_at, sort_time)
            VALUES (%(type)s, %(key)s, %(payload)s, %(prio)s, now() + make_interval(secs => %(delay)s::float8),
                    now() - make_interval(secs => %(age)s::float8), %(sort)s)
            ON CONFLICT (dedupe_key) DO UPDATE SET
                requested_at    = now() - make_interval(secs => %(age)s::float8),
                payload         = EXCLUDED.payload,
                sort_time       = COALESCE(EXCLUDED.sort_time, jobs.sort_time),
                priority        = GREATEST(jobs.priority, EXCLUDED.priority),
                requeue         = CASE WHEN %(rr)s THEN (jobs.status = 'running') ELSE jobs.requeue END,
                status          = CASE WHEN jobs.status = 'running' THEN 'running' ELSE 'queued' END,
                attempt_count   = CASE WHEN jobs.status IN ('done', 'failed') THEN 0 ELSE jobs.attempt_count END,
                next_attempt_at = CASE WHEN jobs.status IN ('done', 'failed')
                                       THEN EXCLUDED.next_attempt_at
                                       -- 화면이 기다리는 것(높은 순위)이면 실패 뒤 미뤄 둔 시각을 지금으로 당긴다
                                       WHEN jobs.status = 'queued' AND EXCLUDED.priority >= %(iprio)s
                                       THEN LEAST(jobs.next_attempt_at, EXCLUDED.next_attempt_at)
                                       ELSE jobs.next_attempt_at END,
                error_code      = CASE WHEN jobs.status IN ('done', 'failed') THEN NULL ELSE jobs.error_code END,
                error_summary   = CASE WHEN jobs.status IN ('done', 'failed') THEN NULL ELSE jobs.error_summary END,
                finished_at     = NULL
            RETURNING id",
            vec![
                ("type", Arg::from(job_type)),
                ("key", Arg::from(dedupe_key)),
                ("payload", Arg::Json(payload)),
                ("prio", Arg::from(o.priority)),
                ("delay", Arg::Float(o.delay_seconds)),
                ("rr", Arg::Bool(o.requeue_running)),
                ("age", Arg::Float(o.age_ms / 1000.0)),
                ("sort", Arg::from(o.sort_time)),
                ("iprio", Arg::from(INTERACTIVE_PRIORITY)),
            ],
        )
        .await?;
    if o.notify {
        conn.exec("SELECT pg_notify(%s, '')", args![JOB_CHANNEL]).await?;
    }
    Ok(row.map(|r| r.i64(0)).unwrap_or(0))
}

/// 간단한 호출: 기본 옵션
pub async fn enqueue_simple(conn: &Db, job_type: &str, dedupe_key: &str, payload: J) -> Result<i64, DbError> {
    enqueue(conn, job_type, dedupe_key, payload, Enq::default()).await
}

pub async fn recover_expired(conn: &Db) -> Result<usize, DbError> {
    conn.exec(
        "UPDATE jobs SET
            status        = CASE WHEN requeue OR attempt_count < max_attempts THEN 'queued' ELSE 'failed' END,
            attempt_count = CASE WHEN requeue THEN 0 ELSE attempt_count END,
            requeue       = false,
            lease_until   = NULL,
            finished_at   = CASE WHEN requeue OR attempt_count < max_attempts THEN NULL ELSE now() END,
            error_code    = CASE WHEN requeue THEN NULL ELSE 'lease_expired' END
        WHERE status = 'running' AND lease_until < now()",
        args![],
    )
    .await
}

fn claim_sql(extra: &str, order: &str) -> String {
    format!(
        "UPDATE jobs SET
            status        = 'running',
            attempt_count = attempt_count + 1,
            claim_seq     = claim_seq + 1,
            started_at    = now(),
            lease_until   = now() + make_interval(secs => %(lease)s::float8)
        WHERE id = (
            SELECT id FROM jobs
            WHERE status = 'queued' AND job_type = ANY(%(types)s) AND next_attempt_at <= now() {extra}
            ORDER BY {order}
            LIMIT 1
            FOR UPDATE SKIP LOCKED
        )
        RETURNING id, job_type, dedupe_key, payload, attempt_count, claim_seq, priority"
    )
}

pub async fn claim(conn: &Db, job_types: &[&str], lease_seconds: f64, interactive_only: bool) -> Result<Option<Job>, DbError> {
    recover_expired(conn).await?;
    let types: Vec<String> = job_types.iter().map(|s| s.to_string()).collect();
    let params = || vec![("lease", Arg::Float(lease_seconds)), ("types", Arg::from(types.clone()))];
    let mut row = conn
        .qn1(
            &claim_sql(&format!("AND priority >= {INTERACTIVE_PRIORITY}"), "priority DESC, requested_at DESC"),
            params(),
        )
        .await?;
    if row.is_none() && !interactive_only {
        row = conn.qn1(&claim_sql("", "priority DESC, sort_time DESC NULLS LAST, id"), params()).await?;
    }
    Ok(row.map(|r| Job {
        id: r.i64(0),
        job_type: r.s(1),
        dedupe_key: r.s(2),
        payload: r.json(3),
        attempt_count: r.i64(4),
        claim_seq: r.i64(5),
        priority: r.i64(6),
    }))
}

/// 이 종류의 작업 중 가장 먼저 다시 볼 시각까지 남은 초 (미뤄 둔 작업, 끝나지 않은 임대). 없으면 None.
/// 일이 없을 때 정해진 간격으로 DB 를 묻지 않고 이 시각까지 잔다.
pub async fn next_due(conn: &Db, job_types: &[&str]) -> Result<Option<f64>, DbError> {
    let types: Vec<String> = job_types.iter().map(|s| s.to_string()).collect();
    let r = conn
        .q1(
            "SELECT extract(epoch FROM least(
                (SELECT min(next_attempt_at) FROM jobs WHERE status = 'queued' AND job_type = ANY(%s)),
                (SELECT min(lease_until) FROM jobs WHERE status = 'running')) - now())::float8",
            args![types],
        )
        .await?;
    Ok(r.and_then(|r| r.get::<_, Option<f64>>(0)))
}

pub async fn extend_lease(conn: &Db, job: &Job, lease_seconds: f64) -> Result<bool, DbError> {
    Ok(conn
        .exec(
            "UPDATE jobs SET lease_until = now() + make_interval(secs => %s::float8) WHERE id = %s AND status = 'running' AND claim_seq = %s",
            args![lease_seconds, job.id, job.claim_seq],
        )
        .await?
        == 1)
}

pub async fn complete(conn: &Db, job: &Job) -> Result<bool, DbError> {
    Ok(conn
        .exec(
            "UPDATE jobs SET
                status          = CASE WHEN requeue THEN 'queued' ELSE 'done' END,
                attempt_count   = CASE WHEN requeue THEN 0 ELSE attempt_count END,
                next_attempt_at = CASE WHEN requeue THEN now() ELSE next_attempt_at END,
                finished_at     = CASE WHEN requeue THEN NULL ELSE now() END,
                requeue         = false,
                lease_until     = NULL,
                error_code      = NULL,
                error_summary   = NULL
            WHERE id = %s AND status = 'running' AND claim_seq = %s",
            args![job.id, job.claim_seq],
        )
        .await?
        == 1)
}

pub async fn defer(conn: &Db, job: &Job, delay_seconds: f64) -> Result<bool, DbError> {
    Ok(conn
        .qn(
            "UPDATE jobs SET
                status          = 'queued',
                next_attempt_at = CASE WHEN requeue THEN now()
                                       ELSE now() + make_interval(secs => %(delay)s::float8) END,
                attempt_count   = CASE WHEN requeue THEN 0 ELSE attempt_count - 1 END,
                requeue         = false,
                lease_until     = NULL
            WHERE id = %(id)s AND status = 'running' AND claim_seq = %(seq)s RETURNING id",
            vec![("delay", Arg::Float(delay_seconds)), ("id", Arg::from(job.id)), ("seq", Arg::from(job.claim_seq))],
        )
        .await?
        .len()
        == 1)
}

pub async fn fail(conn: &Db, job: &Job, error_code: &str, summary: &str, retryable: bool) -> Result<bool, DbError> {
    Ok(conn
        .qn(
            "UPDATE jobs SET
                status = CASE WHEN requeue OR (%(retryable)s AND attempt_count < max_attempts)
                              THEN 'queued' ELSE 'failed' END,
                next_attempt_at = CASE
                    WHEN requeue THEN now()
                    ELSE now() + make_interval(secs => LEAST(30 * power(2, attempt_count - 1), %(cap)s)::float8)
                END,
                attempt_count = CASE WHEN requeue THEN 0 ELSE attempt_count END,
                finished_at = CASE WHEN requeue OR (%(retryable)s AND attempt_count < max_attempts)
                                   THEN NULL ELSE now() END,
                requeue = false,
                lease_until = NULL,
                error_code = %(code)s,
                error_summary = %(summary)s
            WHERE id = %(id)s AND status = 'running' AND claim_seq = %(seq)s RETURNING id",
            vec![
                ("retryable", Arg::Bool(retryable)),
                ("cap", Arg::from(MAX_BACKOFF_SECONDS)),
                ("code", Arg::from(error_code)),
                ("summary", Arg::from(crate::util::trunc_chars(summary, ERROR_SUMMARY_MAX))),
                ("id", Arg::from(job.id)),
                ("seq", Arg::from(job.claim_seq)),
            ],
        )
        .await?
        .len()
        == 1)
}
