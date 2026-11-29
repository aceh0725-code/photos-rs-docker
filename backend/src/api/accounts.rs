//! 자체 계정 방식(AUTH_MODE=local)의 계정 관리: 첫 관리자 만들기, 계정 목록·추가·삭제, 비밀번호 바꾸기.
//! 시놀로지(DSM) 방식에서는 /api/auth/mode 만 답하고 나머지는 404 다.
use axum::body::Bytes;
use axum::extract::Path;
use axum::routing::{get, patch, post};
use axum::Router;
use serde::Deserialize;
use serde_json::json;

use crate::args;
use crate::db::RowExt;
use crate::localauth::{self, account_ok, password_ok};
use crate::req::{parse_body, str_max};
use crate::web::*;

pub fn routes() -> Router {
    Router::new()
        .route("/api/auth/mode", get(mode))
        .route("/api/auth/setup", post(setup))
        .route("/api/auth/password", post(change_password))
        .route("/api/accounts", get(list).post(create))
        .route("/api/accounts/{account}", patch(update).delete(remove))
}

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "no-store")];

fn local(ctx: &Ctx) -> ApiResult<&localauth::LocalAuth> {
    ctx.st.dsm.local().ok_or_else(ApiError::not_found)
}

/// 로그인 화면이 묻는다: 어떤 방식인지, 첫 관리자를 만들어야 하는지. 계정 이름이나 수는 알려 주지 않는다.
async fn mode(ctx: Ctx) -> ApiResult {
    let st = &ctx.st.settings;
    let Some(l) = ctx.st.dsm.local() else {
        return Ok(json_with(&json!({"mode": "dsm", "setup": false}), &NO_STORE));
    };
    // 첫 관리자 만들기는 시놀로지 없이 쓸 때만 (hybrid 에서는 시놀로지 관리자가 로그인해서 앱 계정을 만든다)
    let none = {
        let conn = ctx.db().await?;
        localauth::count(&conn).await? == 0
    };
    let setup = !st.auth_dsm && none;
    Ok(json_with(
        &json!({
            "mode": if st.auth_dsm { "hybrid" } else { "local" },
            "setup": setup,
            // 0.76.0: "Synology 계정으로 로그인" 버튼을 보일지, 앱 계정이 하나라도 있는지 (없으면 화면이 시놀로지 로그인부터 보인다). 계정 이름이나 수는 알려 주지 않는다.
            "synology": ctx.st.dsm.synology_login(),
            "accounts": !none,
            "min_password": localauth::MIN_PASSWORD_CHARS,
            // 앱 계정에게 개인 폴더가 없으면 false (화면이 전체/개인/공유 고르기를 숨긴다). hybrid 는 시놀로지 계정도 있으니 로그인한 뒤에 정한다.
            "scopes": st.auth_dsm || l.has_scopes(),
        }),
        &NO_STORE,
    ))
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct NewAccount {
    #[serde(deserialize_with = "str_max::<_, 64>")]
    account: String,
    #[serde(deserialize_with = "str_max::<_, 1024>")]
    password: String,
    #[serde(default)]
    is_admin: bool,
}

fn check_new(account: &str, password: &str) -> ApiResult<()> {
    if !account_ok(account) {
        return Err(ApiError::unprocessable("account: 소문자·숫자·.-_ 만, 32자까지"));
    }
    if !password_ok(password) {
        return Err(ApiError::unprocessable("password: too short"));
    }
    Ok(())
}

/// 계정이 하나도 없을 때만: 첫 관리자를 만든다. 그 뒤로는 언제나 404.
async fn setup(ctx: Ctx, body: Bytes) -> ApiResult {
    let l = local(&ctx)?.clone();
    if ctx.st.settings.auth_dsm {
        return err(404, "not found");
    }
    let NewAccount { account, password, .. } = parse_body(&body)?;
    ctx.check_origin()?;
    let account = account.trim().to_lowercase();
    check_new(&account, &password)?;
    let mut conn = ctx.db().await?;
    let made: anyhow::Result<bool> = crate::tx!(conn, {
        // 두 사람이 동시에 눌러도 한 명만 관리자가 되게 잠근다
        conn.exec("SELECT pg_advisory_xact_lock(778201)", args![]).await?;
        if localauth::count(&conn).await? > 0 {
            return Ok(false);
        }
        localauth::create(&conn, &account, &password, true).await
    });
    if !made? {
        return err(404, "not found");
    }
    l.ensure_home(&account);
    tracing::info!("first admin account created (local auth)");
    Ok(no_content())
}

async fn admin(ctx: &Ctx) -> ApiResult<crate::sessions::AppSession> {
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    if !me.is_admin {
        return err(403, "admin only");
    }
    Ok(me)
}

async fn list(ctx: Ctx) -> ApiResult {
    local(&ctx)?;
    let me = admin(&ctx).await?;
    let conn = ctx.db().await?;
    let rows = conn
        .q(
            "SELECT l.account, l.is_admin, l.created_at, u.last_login_at FROM local_users l \
             LEFT JOIN users u ON u.dsm_account = l.account ORDER BY l.created_at, l.account",
            args![],
        )
        .await?;
    let items: Vec<_> = rows
        .iter()
        .map(|r| {
            json!({
                "account": r.s(0),
                "is_admin": r.bool(1),
                "created_at": r.ts(2).to_rfc3339(),
                "last_login_at": r.ots(3).map(|t| t.to_rfc3339()),
                "me": me.local && r.s(0) == me.account,
            })
        })
        .collect();
    Ok(json_with(&json!({"items": items, "min_password": localauth::MIN_PASSWORD_CHARS}), &NO_STORE))
}

async fn create(ctx: Ctx, body: Bytes) -> ApiResult {
    let l = local(&ctx)?.clone();
    let NewAccount { account, password, is_admin } = parse_body(&body)?;
    ctx.check_origin()?;
    admin(&ctx).await?;
    ctx.check_csrf()?;
    let account = account.trim().to_lowercase();
    check_new(&account, &password)?;
    let conn = ctx.db().await?;
    // 시놀로지 계정으로 이미 쓰는 아이디로는 만들지 않는다: 두 사람이 한 계정(앨범·즐겨찾기)으로 합쳐지지 않게
    if ctx.st.settings.auth_dsm
        && conn
            .q1("SELECT 1 FROM users WHERE dsm_account = %s AND (dsm_uid IS NULL OR dsm_uid >= 0)", args![account.clone()])
            .await?
            .is_some()
    {
        return err(409, "account exists");
    }
    if !localauth::create(&conn, &account, &password, is_admin).await? {
        return err(409, "account exists");
    }
    l.ensure_home(&account);
    Ok(no_content())
}

/// 그 계정의 로그인을 모두 끊는다 (비밀번호를 바꿨거나 계정을 지웠을 때). keep 은 남길 세션.
async fn end_sessions(ctx: &Ctx, conn: &crate::db::Db, account: &str, keep: Option<&[u8]>) -> ApiResult<()> {
    let Some(u) = conn.q1("SELECT id FROM users WHERE dsm_account = %s", args![account.to_string()]).await? else { return Ok(()) };
    let uid = u.i64(0);
    ctx.st.sessions.invalidate_user(uid);
    conn.exec(
        "UPDATE sessions SET revoked_at = now() WHERE user_id = %s AND revoked_at IS NULL AND (%s::bytea IS NULL OR token_hash <> %s)",
        args![uid, keep.map(|k| k.to_vec()), keep.map(|k| k.to_vec())],
    )
    .await?;
    ctx.st.sessions.invalidate_user(uid);
    Ok(())
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Patch {
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    is_admin: Option<bool>,
}

async fn admins(conn: &crate::db::Db) -> ApiResult<i64> {
    Ok(conn.q1("SELECT count(*) FROM local_users WHERE is_admin", args![]).await?.map(|r| r.i64(0)).unwrap_or(0))
}

/// 관리자가 남의 비밀번호를 새로 정하거나 관리자 여부를 바꾼다.
async fn update(Path(account): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    local(&ctx)?;
    let Patch { password, is_admin } = parse_body(&body)?;
    ctx.check_origin()?;
    let me = admin(&ctx).await?;
    ctx.check_csrf()?;
    if !account_ok(&account) {
        return err(404, "not found");
    }
    let conn = ctx.db().await?;
    let Some(row) = conn.q1("SELECT is_admin FROM local_users WHERE account = %s", args![account.clone()]).await? else {
        return err(404, "not found");
    };
    if let Some(p) = &password {
        if !password_ok(p) {
            return Err(ApiError::unprocessable("password: too short"));
        }
    }
    if let Some(a) = is_admin {
        if !a && row.bool(0) && !ctx.st.settings.auth_dsm && admins(&conn).await? <= 1 {
            return err(409, "last admin");
        }
        conn.exec("UPDATE local_users SET is_admin = %s WHERE account = %s", args![a, account.clone()]).await?;
        conn.exec("UPDATE users SET is_admin = %s WHERE dsm_account = %s", args![a, account.clone()]).await?;
        if let Some(u) = conn.q1("SELECT id FROM users WHERE dsm_account = %s", args![account.clone()]).await? {
            ctx.st.sessions.invalidate_user(u.i64(0));
        }
    }
    if let Some(p) = &password {
        localauth::set_password(&conn, &account, p).await?;
        let keep = if me.local && account == me.account { Some(me.token_hash.as_slice()) } else { None };
        end_sessions(&ctx, &conn, &account, keep).await?;
    }
    Ok(no_content())
}

async fn remove(Path(account): Path<String>, ctx: Ctx) -> ApiResult {
    local(&ctx)?;
    ctx.check_origin()?;
    let me = admin(&ctx).await?;
    ctx.check_csrf()?;
    if !account_ok(&account) {
        return err(404, "not found");
    }
    if me.local && account == me.account {
        return err(409, "cannot delete yourself");
    }
    let conn = ctx.db().await?;
    let Some(row) = conn.q1("SELECT is_admin FROM local_users WHERE account = %s", args![account.clone()]).await? else {
        return err(404, "not found");
    };
    if row.bool(0) && !ctx.st.settings.auth_dsm && admins(&conn).await? <= 1 {
        return err(409, "last admin");
    }
    // 사진 파일과 개인 폴더는 건드리지 않는다. 로그인만 못 하게 된다.
    conn.exec("DELETE FROM local_users WHERE account = %s", args![account.clone()]).await?;
    end_sessions(&ctx, &conn, &account, None).await?;
    Ok(no_content())
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct ChangePw {
    #[serde(deserialize_with = "str_max::<_, 1024>")]
    current: String,
    #[serde(deserialize_with = "str_max::<_, 1024>")]
    new: String,
}

/// 내 비밀번호 바꾸기. 지금 비밀번호를 알아야 하고, 다른 기기의 로그인은 끊긴다.
async fn change_password(ctx: Ctx, body: Bytes) -> ApiResult {
    local(&ctx)?;
    let ChangePw { current, new } = parse_body(&body)?;
    ctx.check_origin()?;
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    ctx.check_csrf()?;
    if !me.local {
        // 시놀로지 계정의 비밀번호는 DSM 에서 바꾼다
        return err(404, "not found");
    }
    if !password_ok(&new) {
        return Err(ApiError::unprocessable("password: too short"));
    }
    // 틀린 비밀번호를 계속 넣어 보는 것을 로그인과 같은 규칙으로 막는다
    let ip = ctx.client_ip.as_deref();
    if let Some(w) = crate::auth::retry_after(&conn, &me.account, ip).await? {
        return Err(ApiError::new(429, "too many attempts").header("Retry-After", w.to_string()));
    }
    if !localauth::check_password(&conn, &me.account, &current).await? {
        crate::auth::record_failure(&conn, &me.account, ip).await?;
        return err(403, "wrong password");
    }
    localauth::set_password(&conn, &me.account, &new).await?;
    end_sessions(&ctx, &conn, &me.account, Some(me.token_hash.as_slice())).await?;
    Ok(no_content())
}
