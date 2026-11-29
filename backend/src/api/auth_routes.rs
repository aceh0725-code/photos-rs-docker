//! /api/auth: 로그인·로그아웃·세션 목록
use axum::body::Bytes;
use axum::extract::Path;
use axum::routing::{delete, get, post};
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value as J};

use crate::auth::{self, LoginError};
use crate::db::RowExt;
use crate::sessions::csrf_token;
use crate::req::{opt_str_max, parse_body, str_max};
use crate::web::*;

/// POST /api/auth/login 본문
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct LoginReq {
    #[serde(deserialize_with = "str_max::<_, 128>")]
    pub account: String,
    #[serde(deserialize_with = "str_max::<_, 1024>")]
    pub password: String,
    #[serde(default, deserialize_with = "opt_str_max::<_, 16>")]
    pub otp: Option<String>,
    /// 0.76.0: 어느 쪽 계정으로 로그인하는지. "app" = 앱 계정만, "synology" = 시놀로지 계정만. 없으면 예전처럼 앱 계정 먼저, 없으면 시놀로지.
    #[serde(default, deserialize_with = "opt_str_max::<_, 16>")]
    pub provider: Option<String>,
}

/// POST /api/auth/sessions/device 본문
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct DeviceReq {
    #[serde(default, deserialize_with = "opt_str_max::<_, 64>")]
    pub model: Option<String>,
    #[serde(default, deserialize_with = "opt_str_max::<_, 16>")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "opt_str_max::<_, 200>")]
    pub name: Option<String>,
}

pub fn routes() -> Router {
    Router::new()
        .route("/api/auth/login", post(login))
        .route("/api/auth/check", get(check))
        .route("/api/auth/session", get(current_session))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/sessions", get(list_sessions))
        .route("/api/auth/sessions/{sid}", delete(revoke_session))
        .route("/api/auth/sessions/revoke-others", post(revoke_others))
        .route("/api/auth/sessions/device", post(set_device))
        .route("/api/auth/avatar", get(avatar_get).put(avatar_put).delete(avatar_del))
}

fn session_body(ctx: &Ctx, token: &str, account: &str, is_admin: bool, local: bool) -> J {
    let s = &ctx.st.settings;
    json!({
        "account": account,
        "is_admin": is_admin,
        "csrf": csrf_token(&s.session_secret, token),
        "timezone": s.app_timezone,
        // 로그인 방식 (dsm | local | hybrid), 이 사람이 앱 계정인지, 전체/개인/공유 고르기가 뜻이 있는지 (앱 계정에게 개인 폴더가 없으면 숨긴다)
        "auth_mode": match (s.auth_local, s.auth_dsm) { (true, true) => "hybrid", (true, false) => "local", _ => "dsm" },
        "local_account": local,
        "scopes": !local || ctx.st.dsm.local().map(|l| l.has_scopes()).unwrap_or(true),
    })
}

async fn login(ctx: Ctx, body: Bytes) -> ApiResult {
    let LoginReq { account, password, otp, provider } = parse_body(&body)?;
    let provider = match provider.as_deref() {
        None => None,
        Some("app") => Some(crate::dsm::Provider::App),
        Some("synology") => Some(crate::dsm::Provider::Synology),
        Some(_) => return Err(ApiError::unprocessable("provider: app 또는 synology")),
    };
    if let Some(o) = &otp {
        if !o.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-') {
            return Err(ApiError::unprocessable("otp: string does not match pattern"));
        }
    }
    ctx.check_origin()?;
    let st = &ctx.st;
    let previous = {
        let conn = ctx.db().await?;
        st.sessions.authenticate(&conn, ctx.session_token().as_deref()).await?
    };
    let otp_clean: String = otp.unwrap_or_default().replace([' ', '-'], "");
    let ua = ctx.header("user-agent");
    let result = auth::login(
        &st.pool,
        &st.settings,
        &st.sessions,
        &st.dsm,
        &account,
        &password,
        ctx.client_ip.as_deref(),
        ua.as_deref(),
        if otp_clean.is_empty() { None } else { Some(otp_clean.as_str()) },
        provider,
    )
    .await;
    let result = match result {
        Ok(r) => r,
        Err(LoginError::OtpRequired) => return err(428, "otp required"),
        Err(LoginError::Failed) => return err(401, "invalid credentials"),
        Err(LoginError::Blocked(w)) => return Err(ApiError::new(429, "too many attempts").header("Retry-After", w.to_string())),
        Err(LoginError::Unavailable) => return err(503, "login unavailable"),
        Err(LoginError::Internal(e)) => return Err(e.into()),
    };
    st.authz.revalidate_after_login(result.token.clone());
    if let Some(p) = previous {
        let conn = ctx.db().await?;
        st.sessions.revoke(&conn, &p.token_hash).await?;
    }
    let mut r = json_response(&session_body(&ctx, &result.token, &result.account, result.is_admin, result.local));
    let secure = st.settings.cookie_secure;
    set_cookie(&mut r, cookie_name(secure), &result.token, Some(st.settings.session_absolute_seconds), "/", true, secure, "strict");
    Ok(r)
}

/// "연결 확인"이 보는 사실들 (DB·DSM 상태 글자는 "ok …ms" 로 시작하면 정상).
struct CheckFacts {
    db: String,
    dsm: String,
    session_secret: bool,
    origin: Option<String>,
    origin_ok: bool,
    allowed: Vec<String>,
    cookie_secure: bool,
}

fn is_ok(s: &str) -> bool {
    s.starts_with("ok")
}

/// 로그인하지 않은 호출에는 정상 여부(ok)와 이 주소가 허용되는지만 알려 준다.
/// 내부 상태(DB·DSM 응답, 허용 주소 목록, 버전)는 로그인한 사용자에게만 준다.
fn check_body(authed: bool, f: &CheckFacts) -> J {
    let ok = is_ok(&f.db) && is_ok(&f.dsm) && f.session_secret && f.origin_ok;
    if !authed {
        return json!({ "ok": ok, "origin_allowed": f.origin_ok });
    }
    json!({
        "ok": ok,
        "version": env!("CARGO_PKG_VERSION"),
        "db": f.db,
        "dsm": f.dsm,
        "session_secret": f.session_secret,
        "origin": f.origin,
        "origin_allowed": f.origin_ok,
        "allowed_origins": f.allowed,
        "cookie_secure": f.cookie_secure,
    })
}

/// DB·DSM 확인 결과는 10초 동안 다시 쓴다 (로그인 없이 부를 수 있어 DSM 을 자꾸 두드리지 않게).
const CHECK_TTL: std::time::Duration = std::time::Duration::from_secs(10);
static CHECK_CACHE: std::sync::Mutex<Option<(std::time::Instant, String, String)>> = std::sync::Mutex::new(None);

/// 로그인 화면의 "연결 확인". 로그인 없이 부를 수 있으므로 경로·계정 같은 내용은 내보내지 않는다.
async fn check(ctx: Ctx) -> ApiResult {
    let st = &ctx.st;
    let cached = CHECK_CACHE.lock().ok().and_then(|c| c.as_ref().filter(|(t, _, _)| t.elapsed() < CHECK_TTL).map(|(_, d, s)| (d.clone(), s.clone())));
    let (db, dsm) = match cached {
        Some(x) => x,
        None => {
            let t0 = std::time::Instant::now();
            let db = match crate::db::get(&st.pool).await {
                Ok(c) => match c.q("SELECT count(*) FROM users", vec![]).await {
                    Ok(_) => format!("ok {}ms", t0.elapsed().as_millis()),
                    Err(e) => format!("오류: {}", e.sqlstate().unwrap_or("?")),
                },
                Err(e) => format!("연결 실패: {e}"),
            };
            let t1 = std::time::Instant::now();
            let dsm = match st.dsm.ping().await {
                Ok(()) => format!("ok {}ms", t1.elapsed().as_millis()),
                Err(e) => e,
            };
            if let Ok(mut c) = CHECK_CACHE.lock() {
                *c = Some((std::time::Instant::now(), db.clone(), dsm.clone()));
            }
            (db, dsm)
        }
    };
    let origin = ctx.header("origin").or_else(|| ctx.q("origin").filter(|o| o.len() < 200)).or_else(|| ctx.header("referer").map(|r| r.split('/').take(3).collect::<Vec<_>>().join("/")));
    let allowed = st.settings.app_origins();
    let origin_ok = allowed.is_empty() || origin.as_ref().map(|o| allowed.contains(&o.trim_end_matches('/').to_string())).unwrap_or(true);
    let authed = match ctx.db().await {
        Ok(conn) => matches!(ctx.optional_session(&conn).await, Ok(Some(_))),
        Err(_) => false,
    };
    let facts = CheckFacts {
        db,
        dsm,
        session_secret: st.settings.session_secret.len() >= crate::config::MIN_SECRET_LENGTH,
        origin,
        origin_ok,
        allowed,
        cookie_secure: st.settings.cookie_secure,
    };
    if !authed && !check_body(false, &facts)["ok"].as_bool().unwrap_or(false) {
        // 화면에는 자세히 보이지 않으므로 운영자가 볼 수 있게 서버 기록에 남긴다
        tracing::warn!("auth check: db={} dsm={} session_secret={} origin={:?} origin_allowed={}", facts.db, facts.dsm, facts.session_secret, facts.origin, facts.origin_ok);
    }
    Ok(json_with(&check_body(authed, &facts), &[("Cache-Control", "no-store")]))
}

async fn current_session(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    drop(conn);
    Ok(json_response(&session_body(&ctx, &ctx.session_token().unwrap_or_default(), &s.account, s.is_admin, s.local)))
}

async fn logout(ctx: Ctx) -> ApiResult {
    let st = &ctx.st;
    let session = {
        let conn = ctx.db().await?;
        ctx.optional_session(&conn).await?
    };
    if session.is_some() {
        ctx.check_origin()?;
        ctx.check_csrf()?;
        auth::logout(&st.pool, &st.sessions, &st.dsm, ctx.session_token().as_deref()).await?;
    }
    let mut r = no_content();
    let secure = st.settings.cookie_secure;
    delete_cookie(&mut r, cookie_name(secure), "/", true, secure, "strict");
    Ok(r)
}

fn device(ua: Option<&str>) -> String {
    let u = ua.unwrap_or("");
    let oses = [("Android", "안드로이드"), ("iPhone", "아이폰"), ("iPad", "아이패드"), ("Windows", "윈도우"), ("Mac OS X", "맥"), ("CrOS", "크롬북"), ("Linux", "리눅스")];
    let brs = [("SamsungBrowser", "삼성 인터넷"), ("Edg", "엣지"), ("OPR", "오페라"), ("Firefox", "파이어폭스"), ("CriOS", "크롬"), ("Chrome", "크롬"), ("Safari", "사파리")];
    let os = oses.iter().find(|(k, _)| u.contains(k)).map(|x| x.1).unwrap_or("알 수 없는 기기");
    let br = brs.iter().find(|(k, _)| u.contains(k)).map(|x| x.1).unwrap_or("브라우저");
    format!("{br} · {os}")
}

/// 브라우저가 알려 준 모델 코드를 사람이 읽는 이름으로. 모르는 코드는 그대로 보인다.
fn model_name(code: &str) -> String {
    let c = code.trim();
    let u = c.to_ascii_uppercase();
    // 삼성: SM-S948N → S948 (끝의 지역 글자는 뺀다)
    if let Some(r) = u.strip_prefix("SM-") {
        let base: String = r.chars().take_while(|ch| ch.is_ascii_alphanumeric()).collect();
        let core = if base.len() > 4 { &base[..4] } else { &base[..] };
        const SAMSUNG: &[(&str, &str)] = &[
            ("S948", "갤럭시 S26 울트라"), ("S947", "갤럭시 S26+"), ("S942", "갤럭시 S26"), ("S937", "갤럭시 S25 엣지"),
            ("S938", "갤럭시 S25 울트라"), ("S936", "갤럭시 S25+"), ("S931", "갤럭시 S25"), ("S731", "갤럭시 S25 FE"),
            ("S928", "갤럭시 S24 울트라"), ("S926", "갤럭시 S24+"), ("S921", "갤럭시 S24"), ("S721", "갤럭시 S24 FE"),
            ("S918", "갤럭시 S23 울트라"), ("S916", "갤럭시 S23+"), ("S911", "갤럭시 S23"), ("S711", "갤럭시 S23 FE"),
            ("S908", "갤럭시 S22 울트라"), ("S906", "갤럭시 S22+"), ("S901", "갤럭시 S22"),
            ("G998", "갤럭시 S21 울트라"), ("G996", "갤럭시 S21+"), ("G991", "갤럭시 S21"), ("G990", "갤럭시 S21 FE"),
            ("G988", "갤럭시 S20 울트라"), ("G986", "갤럭시 S20+"), ("G981", "갤럭시 S20"), ("G781", "갤럭시 S20 FE"),
            ("G977", "갤럭시 S10 5G"), ("G975", "갤럭시 S10+"), ("G973", "갤럭시 S10"), ("G970", "갤럭시 S10e"),
            ("N986", "갤럭시 노트20 울트라"), ("N981", "갤럭시 노트20"), ("N976", "갤럭시 노트10+"), ("N971", "갤럭시 노트10"),
            ("F966", "갤럭시 Z 폴드7"), ("F956", "갤럭시 Z 폴드6"), ("F946", "갤럭시 Z 폴드5"), ("F936", "갤럭시 Z 폴드4"),
            ("F926", "갤럭시 Z 폴드3"), ("F766", "갤럭시 Z 플립7"), ("F761", "갤럭시 Z 플립7 FE"), ("F741", "갤럭시 Z 플립6"),
            ("F731", "갤럭시 Z 플립5"), ("F721", "갤럭시 Z 플립4"), ("F711", "갤럭시 Z 플립3"),
            ("X910", "갤럭시 탭 S9 울트라"), ("X810", "갤럭시 탭 S9+"), ("X710", "갤럭시 탭 S9"),
            ("X920", "갤럭시 탭 S10 울트라"), ("X820", "갤럭시 탭 S10+"),
        ];
        if let Some((_, n)) = SAMSUNG.iter().find(|(k, _)| core == *k) {
            return n.to_string();
        }
        if let Some(rest) = core.strip_prefix('A') {
            if rest.len() >= 2 && rest.chars().all(|ch| ch.is_ascii_digit()) {
                return format!("갤럭시 A{}", &rest[..2]);
            }
        }
        return format!("갤럭시 ({c})");
    }
    if u.starts_with("PIXEL") {
        return c.replacen("Pixel", "픽셀", 1);
    }
    c.to_string()
}

fn clean_text(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

async fn list_sessions(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    let rows = conn
        .q(
            "SELECT encode(substr(token_hash, 1, 8), 'hex'), user_agent, client_ip, created_at, last_seen_at, token_hash, device_model, device_name FROM sessions \
             WHERE user_id = %s AND revoked_at IS NULL AND expires_at > now() AND last_seen_at > now() - make_interval(secs => %s::float8) \
             ORDER BY last_seen_at DESC LIMIT 50",
            crate::args![me.user_id, ctx.st.settings.session_idle_seconds],
        )
        .await?;
    let out: Vec<J> = rows
        .iter()
        .map(|r| {
            let ua = device(r.os(1).as_deref());
            let model = r.os(6).filter(|m| !m.trim().is_empty()).map(|m| model_name(&m));
            let name = r.os(7).filter(|m| !m.trim().is_empty());
            // 이름: 사용자가 붙인 이름 → "계정의 모델" → 브라우저·OS
            let label = match (&name, &model) {
                (Some(n), _) => n.clone(),
                (None, Some(m)) => format!("{}의 {}", me.account, m),
                _ => ua.clone(),
            };
            json!({
                "id": r.s(0),
                "device": label,
                "browser": ua,
                "model": model,
                "named": name.is_some(),
                "ip": r.v(2).to_json(),
                "created_at": crate::util::py_isoformat(&r.ts(3)),
                "last_seen_at": crate::util::py_isoformat(&r.ts(4)),
                "current": r.obytes(5).unwrap_or_default() == me.token_hash,
            })
        })
        .collect();
    Ok(json_with(&json!({"sessions": out}), &[("Cache-Control", "no-store")]))
}

/// 기기 정보: {model} 은 지금 기기(브라우저가 알려 준 모델 코드, 바뀌었을 때만 씀),
/// {id, name} 은 내 세션 하나에 이름 붙이기 (빈 이름이면 지움).
async fn set_device(ctx: Ctx, body: Bytes) -> ApiResult {
    let DeviceReq { model, id, name } = parse_body(&body)?;
    ctx.check_origin()?;
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    ctx.check_csrf()?;
    if let Some(m) = model {
        let m = clean_text(&m, 64);
        if !m.is_empty() {
            conn.exec(
                "UPDATE sessions SET device_model = %s WHERE token_hash = %s AND device_model IS DISTINCT FROM %s",
                crate::args![m.clone(), me.token_hash.clone(), m],
            )
            .await?;
        }
    }
    if let Some(id) = id {
        if id.len() != 16 || !id.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) {
            return err(404, "not found");
        }
        let n = clean_text(&name.unwrap_or_default(), 40);
        let n: Option<String> = if n.is_empty() { None } else { Some(n) };
        conn.exec(
            "UPDATE sessions SET device_name = %s WHERE user_id = %s AND encode(substr(token_hash, 1, 8), 'hex') = %s AND revoked_at IS NULL",
            crate::args![n, me.user_id, id],
        )
        .await?;
    }
    Ok(no_content())
}

async fn revoke_session(Path(sid): Path<String>, ctx: Ctx) -> ApiResult {
    if sid.len() != 16 || !sid.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) {
        return err(404, "not found");
    }
    ctx.check_origin()?;
    let me = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    ctx.check_csrf()?;
    let st = &ctx.st;
    auth::revoke_sessions(&st.pool, &st.sessions, &st.dsm, me.user_id, &me.token_hash, Some(&sid)).await?;
    Ok(no_content())
}

async fn revoke_others(ctx: Ctx) -> ApiResult {
    ctx.check_origin()?;
    let me = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    ctx.check_csrf()?;
    let st = &ctx.st;
    auth::revoke_sessions(&st.pool, &st.sessions, &st.dsm, me.user_id, &me.token_hash, None).await?;
    Ok(no_content())
}

// ---------------------------------------------------------------- 프로필 사진 (0.59.0)

async fn avatar_get(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let row = conn.q1("SELECT mime, data FROM user_avatars WHERE user_id = %s", crate::args![s.user_id]).await?;
    let Some(r) = row else { return Err(ApiError::not_found()) };
    let data = r.v(1).as_bytes().unwrap_or_default();
    let mut resp = axum::response::Response::builder()
        .status(200)
        .header(axum::http::header::CONTENT_TYPE, r.s(0))
        .body(axum::body::Body::from(data))
        .unwrap();
    set_header(&mut resp, "Cache-Control", "private, no-cache");
    Ok(resp)
}

async fn avatar_put(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    let ct = ctx.header("content-type").unwrap_or_default().to_ascii_lowercase();
    let mime = if ct.starts_with("image/jpeg") {
        "image/jpeg"
    } else if ct.starts_with("image/png") {
        "image/png"
    } else if ct.starts_with("image/webp") {
        "image/webp"
    } else {
        return Err(ApiError::unprocessable("avatar: type"));
    };
    if body.len() < 100 || body.len() > 400_000 {
        return Err(ApiError::unprocessable("avatar: size"));
    }
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    ctx.check_csrf()?;
    conn.exec(
        "INSERT INTO user_avatars (user_id, mime, data, updated_at) VALUES (%s, %s, %s, now()) \
         ON CONFLICT (user_id) DO UPDATE SET mime = EXCLUDED.mime, data = EXCLUDED.data, updated_at = now()",
        crate::args![s.user_id, mime.to_string(), body.to_vec()],
    )
    .await?;
    Ok(no_content())
}

async fn avatar_del(ctx: Ctx) -> ApiResult {
    ctx.check_origin()?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    ctx.check_csrf()?;
    conn.exec("DELETE FROM user_avatars WHERE user_id = %s", crate::args![s.user_id]).await?;
    Ok(no_content())
}

#[cfg(test)]
mod check_tests {
    use super::*;

    fn facts(db: &str, dsm: &str, origin_ok: bool) -> CheckFacts {
        CheckFacts {
            db: db.into(),
            dsm: dsm.into(),
            session_secret: true,
            origin: Some("https://photos.example".into()),
            origin_ok,
            allowed: vec!["https://photos.example".into()],
            cookie_secure: true,
        }
    }

    #[test]
    fn anonymous_gets_only_ok_and_origin_verdict() {
        let b = check_body(false, &facts("ok 3ms", "ok 20ms", true));
        let keys: Vec<&str> = b.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        assert_eq!(keys.len(), 2);
        assert!(keys.contains(&"ok") && keys.contains(&"origin_allowed"));
        assert_eq!(b["ok"], true);
        let s = b.to_string();
        assert!(!s.contains("photos.example") && !s.contains("ms") && !s.contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn ok_needs_everything_healthy() {
        assert_eq!(check_body(false, &facts("연결 실패: x", "ok 1ms", true))["ok"], false);
        assert_eq!(check_body(false, &facts("ok 1ms", "DSM 응답 오류", true))["ok"], false);
        let b = check_body(false, &facts("ok 1ms", "ok 1ms", false));
        assert_eq!(b["ok"], false);
        assert_eq!(b["origin_allowed"], false);
    }

    #[test]
    fn logged_in_gets_details() {
        let b = check_body(true, &facts("ok 3ms", "ok 20ms", true));
        assert_eq!(b["db"], "ok 3ms");
        assert_eq!(b["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(b["allowed_origins"][0], "https://photos.example");
    }
}
