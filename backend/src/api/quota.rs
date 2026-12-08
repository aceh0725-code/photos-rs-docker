//! 0.88.0: 계정별 용량 한도와 사용량 (사용자 결정 2026-12-08: 폴더별이 아니라 계정마다 하나).
//! 사용량 = 그 계정의 개인 폴더(시놀로지 homes/<아이디>, 앱 폴더 library/users/<아이디>)에 색인된 파일 크기의 합.
//! 여러 사람이 같이 쓰는 공유 폴더는 누구의 사용량에도 넣지 않는다. DB(색인)만 읽고 디스크는 읽지 않는다.
//! 한도는 앱으로 개인 폴더에 올릴 때만 막는다 (DSM·File Station 으로 직접 넣는 것은 막을 수 없다).
use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::Path;
use axum::routing::{get, put};
use axum::Router;
use serde::Deserialize;
use serde_json::json;

use crate::args;
use crate::config::Settings;
use crate::db::{Db, RowExt};
use crate::req::parse_body;
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
/// 화면의 숫자 칸이 정확히 다룰 수 있는 크기까지만 받는다 (2^53)
const MAX_QUOTA: i64 = 1 << 53;

pub fn routes() -> Router {
    Router::new().route("/api/quota", get(mine)).route("/api/quotas", get(list)).route("/api/quotas/{account}", put(set))
}

/// 계정마다 개인 폴더에 색인된 파일 크기의 합. one 이 있으면 그 계정만 센다.
async fn usage(conn: &Db, s: &Settings, one: Option<&str>) -> ApiResult<HashMap<String, i64>> {
    let keys: Vec<String> = s.sources.iter().filter(|x| x.type_ != "shared").map(|x| x.key.clone()).collect();
    let mut out = HashMap::new();
    if keys.is_empty() {
        return Ok(out);
    }
    let rows = conn
        .q(
            "SELECT source_key, lower(split_part(relative_path, '/', 1)), coalesce(sum(file_size), 0)::int8 FROM assets \
             WHERE source_key = ANY(%s) AND status <> 'missing' AND (source_type = 'home' OR %s = '' OR lower(split_part(relative_path, '/', 1)) = %s) \
             GROUP BY 1, 2",
            args![keys, one.unwrap_or(""), one.unwrap_or("")],
        )
        .await?;
    for r in rows {
        let Some(src) = s.source(&r.s(0)) else { continue };
        // home 소스는 폴더 전체가 한 사람 것, homes 소스는 맨 앞 폴더 이름이 계정 (색인은 그 계정의 사진 폴더만 한다)
        let owner = if src.type_ == "home" { src.owner() } else { Some(r.s(1)).filter(|a| !a.is_empty() && src.allows_dir(a)) };
        let Some(owner) = owner else { continue };
        if one.is_some_and(|a| a != owner) {
            continue;
        }
        *out.entry(owner).or_insert(0) += r.i64(2);
    }
    Ok(out)
}

async fn quota_of(conn: &Db, account: &str) -> ApiResult<Option<i64>> {
    Ok(conn.q1("SELECT quota_bytes FROM user_quotas WHERE account = %s", args![account]).await?.map(|r| r.i64(0)))
}

/// 올리기 전에: 한도가 있는 계정이면 지금 사용량 + 올릴 크기가 한도를 넘지 않는지 본다. 넘으면 507.
/// 아직 색인되지 않은 방금 올린 파일은 사용량에 들어가지 않는다 (색인이 끝나면 들어간다).
pub async fn check(conn: &Db, s: &Settings, account: &str, size: i64) -> ApiResult<()> {
    let account = account.to_lowercase();
    let Some(q) = quota_of(conn, &account).await? else { return Ok(()) };
    let used = usage(conn, s, Some(&account)).await?.get(&account).copied().unwrap_or(0);
    if used.saturating_add(size) > q {
        return Err(ApiError::new(507, "quota exceeded"));
    }
    Ok(())
}

/// 내 사용량과 한도 (한도가 없으면 null). 설정 화면을 열 때 한 번 부른다.
async fn mine(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    let account = me.account.to_lowercase();
    let used = usage(&conn, &ctx.st.settings, Some(&account)).await?.get(&account).copied().unwrap_or(0);
    let quota = quota_of(&conn, &account).await?;
    Ok(json_with(&json!({"used": used, "quota": quota}), &NO_STORE))
}

/// 관리자: 앱 계정과 한 번이라도 로그인한 시놀로지 계정마다 사용량·한도.
async fn list(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    if !me.is_admin {
        return err(403, "admin only");
    }
    let rows = conn
        .q(
            "SELECT t.account, q.quota_bytes FROM (SELECT account FROM local_users UNION SELECT dsm_account FROM users) t \
             LEFT JOIN user_quotas q ON q.account = t.account ORDER BY t.account",
            args![],
        )
        .await?;
    let used = usage(&conn, &ctx.st.settings, None).await?;
    let items: Vec<_> = rows
        .iter()
        .map(|r| json!({"account": r.s(0), "used": used.get(&r.s(0)).copied().unwrap_or(0), "quota": r.oi64(1)}))
        .collect();
    Ok(json_with(&json!({"items": items}), &NO_STORE))
}

#[derive(Deserialize)]
struct SetQuota {
    #[serde(default)]
    quota_bytes: Option<i64>,
}

/// 관리자: 한도 정하기. null 이면 무제한(한도 지움).
async fn set(Path(account): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let SetQuota { quota_bytes } = parse_body(&body)?;
    ctx.check_origin()?;
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    if !me.is_admin {
        return err(403, "admin only");
    }
    ctx.check_csrf()?;
    let account = account.trim().to_lowercase();
    // 목록에 나오는 계정(앱 계정, 로그인한 적 있는 시놀로지 계정)만
    if conn.q1("SELECT 1 FROM local_users WHERE account = %s UNION SELECT 1 FROM users WHERE dsm_account = %s", args![account.clone(), account.clone()]).await?.is_none() {
        return err(404, "not found");
    }
    match quota_bytes {
        None => conn.exec("DELETE FROM user_quotas WHERE account = %s", args![account]).await?,
        Some(q) if q > 0 && q <= MAX_QUOTA => {
            conn.exec(
                "INSERT INTO user_quotas (account, quota_bytes) VALUES (%s, %s) \
                 ON CONFLICT (account) DO UPDATE SET quota_bytes = EXCLUDED.quota_bytes, updated_at = now()",
                args![account, q],
            )
            .await?
        }
        Some(_) => return Err(ApiError::unprocessable("quota_bytes: out of range")),
    };
    Ok(no_content())
}
