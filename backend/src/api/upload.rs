//! 사진 올리기 (예전 api/upload.py): 브라우저에서 보낸 파일을 사용자 본인의 DSM 권한으로 File Station 에 올린다.
//! 앱 서버에는 사진 폴더 쓰기 권한이 없다. 같은 이름이 있으면 덮어쓰지 않고 (1), (2) 를 붙인다.
use std::io::Write;

use axum::body::Body;
use axum::routing::{get, put};
use axum::Router;
use futures::StreamExt;
use serde_json::json;
use unicode_general_category::{get_general_category, GeneralCategory as GC};
use unicode_normalization::UnicodeNormalization;

use crate::config::Settings;
use crate::db::{self, RowExt};
use crate::dsm::{DsmCredentials, DsmError};
use crate::livemotion;
use super::AppState;
use crate::filters::media_kind;
use crate::sessions::AppSession;
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
const NAME_MAX: usize = 150;
const TRIES: usize = 20;
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);

pub fn routes() -> Router {
    Router::new().route("/api/upload/config", get(config)).route("/api/upload/writable", get(writable)).route("/api/upload/diag", get(diag)).route("/api/upload/exists", get(exists)).route("/api/upload", put(upload))
}

fn spool_dir(s: &Settings) -> std::path::PathBuf {
    let d = std::path::Path::new(&s.upload_tmp);
    let writable = d.is_dir() && {
        let c = std::ffi::CString::new(s.upload_tmp.as_bytes()).unwrap_or_default();
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    };
    if !s.upload_tmp.is_empty() && writable {
        d.to_path_buf()
    } else {
        std::env::temp_dir()
    }
}

/// 시놀로지 계정이 DSM 을 거쳐 올릴 수 있는가 (예전 그대로)
fn dsm_available(s: &Settings) -> bool {
    s.upload_enabled && s.auth_dsm && !s.dsm_base_url.is_empty() && s.sources.iter().any(|x| !x.local && (x.type_ == "home" || x.type_ == "homes"))
}

/// 앱 계정이 앱 전용 개인 폴더로 올릴 수 있는가 (api 에 그 폴더가 연결돼 있을 때만)
fn local_available(s: &Settings) -> bool {
    s.upload_enabled && s.auth_local && crate::localauth::LocalAuth::can_upload(&s.sources)
}

pub fn available(s: &Settings) -> bool {
    dsm_available(s) || local_available(s)
}

/// 이 사람이 올릴 수 있는가: 앱 계정은 앱 전용 개인 폴더로, 시놀로지 계정은 DSM 으로
fn available_for(s: &Settings, me: &AppSession) -> bool {
    if me.local {
        local_available(s)
    } else {
        // 0.76.0: 시놀로지 계정도 기본은 앱 폴더(library)로 올린다. 앱 폴더가 없으면 예전처럼 DSM 으로.
        local_available(s) || dsm_available(s)
    }
}

fn is_c(c: char) -> bool {
    matches!(get_general_category(c), GC::Control | GC::Format | GC::Surrogate | GC::PrivateUse | GC::Unassigned)
}

/// 파일 이름만 남긴다 (경로·제어 문자·예약 문자 제거). 사진·영상 확장자가 아니면 None.
pub fn safe_name(name: &str) -> Option<String> {
    let n: String = name.nfc().collect::<String>().replace('\\', "/");
    let n = n.rsplit('/').next().unwrap_or("");
    let n: String = n.chars().filter(|c| !is_c(*c) && !"<>:\"|?*".contains(*c)).collect();
    let n = n.trim_matches(|c| c == ' ' || c == '.').to_string();
    if n.is_empty() || n.starts_with('.') || n.chars().count() > NAME_MAX || media_kind(&n).is_none() {
        return None;
    }
    Some(n)
}

pub fn numbered(name: &str, k: usize) -> String {
    match name.rfind('.') {
        Some(i) => format!("{} ({k}).{}", &name[..i], &name[i + 1..]),
        None => format!("{name} ({k})"),
    }
}

fn dest_label(s: &Settings) -> String {
    let l = s.upload_dest.replacen("/home/", "내 폴더/", 1);
    // 시놀로지 폴더와 함께 쓰는 설치에서는 앱 폴더(library)의 내 폴더임을 적는다
    let lib = s.sources.iter().find(|x| x.local && x.type_ == "homes");
    // 앱 폴더(library/users/<아이디>)에는 Photos 단계가 없다
    let l = if lib.map(|x| x.flat).unwrap_or(false) && local_available(s) { l.replacen("/Photos/", "/", 1) } else { l };
    if s.auth_dsm && local_available(s) {
        // 0.80.3: 폴더 고르기와 같은 경로명 (library/Uploads/...)
        format!("library/{}", l.strip_prefix("내 폴더/").unwrap_or(&l))
    } else {
        l
    }
}

async fn config(ctx: Ctx) -> ApiResult {
    let s = &ctx.st.settings;
    let conn = ctx.db().await?;
    let me = ctx.require_session(&conn).await?;
    Ok(json_with(
        &json!({"enabled": available_for(s, &me), "max_mb": s.upload_max_mb, "unlimited": s.upload_max_mb == 0, "dest": dest_label(s)}),
        &NO_STORE,
    ))
}

/// 고른 폴더의 DSM 경로. 보는 권한이 없는 폴더는 없는 것과 같다. 쓰기 권한은 DSM 이 사용자 계정으로 판정한다.
async fn folder_dest(ctx: &Ctx, s: &AppSession, folder_id: i64) -> ApiResult<String> {
    let conn = ctx.db().await?;
    let row = conn.q1("SELECT source_key, relative_path FROM folders WHERE id = %s", crate::args![folder_id]).await?;
    let Some(row) = row else { return Err(ApiError::not_found()) };
    if !ctx.st.authz.can_read_folder(&conn, s, folder_id).await {
        return Err(ApiError::not_found());
    }
    let Some(src) = ctx.st.settings.source(&row.s(0)).filter(|x| !x.dsm_path.is_empty()) else { return Err(ApiError::not_found()) };
    let rel = row.s(1);
    // 0.78.1: 시놀로지 개인 폴더는 /homes/<계정>/Photos 가 아니라 DSM 이 사용자에게 보여 주는 /home/Photos (일반 계정은 /homes 를 못 본다)
    let p = crate::authz::dsm_folder_path(src, rel.trim_matches('/'));
    if p.is_empty() {
        return Err(ApiError::not_found());
    }
    Ok(p)
}

/// 폴더 고르기 화면용: 이 폴더에 올릴 수 있는지와, 바로 아래 폴더들의 쓰기 권한. 모르는 것은 null 이거나 빠져 있다 (화면은 막지 않는다).
/// 화면에서 폴더를 고르는 동안에만 부른다 (시놀로지 폴더면 DSM 에 두 번 묻는다).
async fn writable(ctx: Ctx) -> ApiResult {
    let Some(folder_id) = ctx.q_int_opt("folder_id")? else { return Err(ApiError::unprocessable("folder_id: field required")) };
    let st = ctx.st.clone();
    let session = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if !available_for(&st.settings, &session) {
        return Err(ApiError::new(404, "upload is off"));
    }
    let Some(creds) = st.sessions.credentials(&session) else { return Err(ApiError::new(401, "authentication required")) };
    let dest = folder_dest(&ctx, &session, folder_id).await?;
    let ((me, raw), kids) = tokio::join!(st.dsm.write_info(&creds, &session.account, &dest), st.dsm.children_write(&creds, &dest));
    // 앱 폴더: 내 폴더 아래는 모두 같다. 읽기 전용 공유 폴더(그 루트 또는 그 안)의 하위도 모두 읽기 전용.
    let share_root = dest.trim_end_matches('/').matches('/').count() == 1;
    let all = if dest.starts_with(crate::config::LIB_PREFIX) {
        json!(me)
    } else if me == Some(false) && (share_root || raw.get("share_read_only").is_some()) {
        json!(false)
    } else {
        json!(null)
    };
    Ok(json_with(&json!({"writable": me, "children": kids, "all_children": all}), &NO_STORE))
}

/// 폴더 고르기가 왜 그렇게 보이는지 보는 진단 (로그인한 본인 것만): 폴더 소스, 앱 폴더 상태, 목록의 각 항목과 DSM 이 알려 준 쓰기 권한 원본.
async fn diag(ctx: Ctx) -> ApiResult {
    let st = ctx.st.clone();
    let session = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let creds = st.sessions.credentials(&session);
    let s = &st.settings;
    let sources: Vec<_> = s
        .sources
        .iter()
        .map(|x| json!({"key": x.key, "type": x.type_, "local": x.local, "flat": x.flat, "root": x.root, "dsm_path": x.dsm_path, "visible_to_me": st.authz.eligible_keys(&session).contains(&x.key)}))
        .collect();
    let mut sections = Vec::new();
    for (row, src, label) in super::folders::entry_rows(&st, &session, None).await? {
        let dest = crate::authz::dsm_folder_path(&src, row.rel.trim_matches('/'));
        let (right, raw, check) = match &creds {
            Some(c) => {
                let (right, raw) = st.dsm.write_info(c, &session.account, &dest).await;
                (right, raw, st.dsm.check_permission_raw(c, &dest).await)
            }
            None => (None, json!(null), json!(null)),
        };
        sections.push(json!({"id": row.id, "key": src.key, "label": label, "folder": row.rel, "dsm_path": dest, "write": right, "dsm_item": raw, "check_permission": check}));
    }
    Ok(json_with(
        &json!({
            "version": env!("CARGO_PKG_VERSION"), "account": session.account, "app_account": session.local,
            "auth_mode": match (s.auth_local, s.auth_dsm) { (true, true) => "hybrid", (true, false) => "local", _ => "dsm" },
            "upload_enabled": s.upload_enabled, "upload_here": available_for(s, &session),
            "app_folder": st.dsm.local().map(|l| l.home_state(&session.account)),
            "sources": sources, "sections": sections,
        }),
        &NO_STORE,
    ))
}

/// 올릴 폴더를 고르지 않았을 때의 자리: <기본 위치>/<연-월>
fn auto_dest(st: &AppState, session: &AppSession) -> Result<String, ApiError> {
    let s = &st.settings;
    let month = chrono::Utc::now().with_timezone(&s.tz()).format("%Y-%m").to_string();
    // 앱 계정의 "내 폴더": 앱 전용 개인 폴더 (UPLOAD_DEST 의 /home 뒤쪽을 그대로 쓴다. 기본 Photos/Uploads)
    // 기본 위치(0.76.0): 누구든 앱 폴더(library)의 내 폴더. UPLOAD_DEST 의 /home 뒤쪽을 그대로 쓴다 (기본 Photos/Uploads)
    let sub = format!("{}/{month}", s.upload_dest.trim_end_matches('/').strip_prefix("/home").unwrap_or("/Photos/Uploads"));
    Ok(match st.dsm.local().filter(|_| local_available(s)).and_then(|l| l.home_dest(&session.account.to_lowercase(), &sub)) {
        Some(d) => d,
        None if session.local => return Err(ApiError::new(404, "upload is off")),
        // 앱 폴더가 없는 설치: 예전처럼 시놀로지 내 폴더로 DSM 이 올린다
        None => format!("{}/{month}", s.upload_dest.trim_end_matches('/')),
    })
}

/// 0.83.0: 올릴 자리에 같은 이름·크기의 파일이 이미 있는지 색인(DB)만 보고 답한다. 디스크는 읽지 않는다.
/// 자동 위치(auto)면 지난달 폴더에 올린 것도 찾도록 <기본 위치> 아래 전체를 본다. 아직 색인 전인 파일은 모른다(그때는 그냥 올린다).
/// 0.85.3: 라이브 포토로 바꾼 사진의 촬영 시각. 색인기(metadata::extract_image)와 같은 방법·시간대로 읽는다. 모르면 None.
pub fn still_capture_time(still: &[u8], tz: &chrono_tz::Tz) -> Option<chrono::DateTime<chrono::Utc>> {
    let suffix = if still.starts_with(&[0xFF, 0xD8]) { ".jpg" } else { ".heic" };
    let mut f = tempfile::Builder::new().suffix(suffix).tempfile().ok()?;
    f.write_all(still).and_then(|_| f.flush()).ok()?;
    crate::worker::metadata::extract_image(f.path(), tz).ok()?.capture_time
}

/// 0.85.3: "기기 원본 이름·크기 → 바꾼 사진 크기·촬영 시각"을 적어 둔다 (/api/folders/match 가 공간 확보에 쓴다).
/// 경로는 적지 않는다 (서버에서 옮기거나 이름을 바꿔도 찾게). 못 적어도 올리기·변환은 그대로 성공으로 둔다.
pub async fn record_live_origin(st: &AppState, orig_name: &str, orig_size: i64, conv_size: i64, ctime: Option<chrono::DateTime<chrono::Utc>>) {
    let r = async {
        let conn = db::get(&st.pool).await?;
        conn.exec(
            "INSERT INTO live_origins (orig_name, orig_size, conv_size, capture_time) VALUES (%s, %s, %s, %s)",
            crate::args![orig_name.to_string(), orig_size, conv_size, ctime],
        )
        .await?;
        Ok::<(), ApiError>(())
    }
    .await;
    if let Err(e) = r {
        tracing::warn!("live origin not recorded ({e:?})");
    }
}

async fn already(st: &AppState, dest: &str, auto: bool, name: &str, size: i64) -> Result<bool, ApiError> {
    let conn = db::get(&st.pool).await?;
    let rows = conn
        .q(
            "SELECT f.source_key, f.relative_path FROM assets a JOIN folders f ON f.id = a.folder_id \
             WHERE a.filename = %s AND a.file_size = %s AND a.status IN ('active', 'processing') LIMIT 200",
            crate::args![name.to_string(), size],
        )
        .await?;
    let base = if auto { dest.rsplit_once('/').map(|x| x.0) } else { None };
    Ok(rows.iter().any(|r| {
        let Some(src) = st.settings.source(&r.s(0)).filter(|x| !x.dsm_path.is_empty()) else { return false };
        let p = crate::authz::dsm_folder_path(src, r.s(1).trim_matches('/'));
        in_dest(&p, dest, base)
    }))
}

fn in_dest(path: &str, dest: &str, base: Option<&str>) -> bool {
    path == dest || base.is_some_and(|b| path.strip_prefix(b).is_some_and(|rest| rest.starts_with('/')))
}

async fn exists(ctx: Ctx) -> ApiResult {
    let (Some(name), Some(size)) = (ctx.q("name"), ctx.q_int_opt("size")?) else { return Err(ApiError::unprocessable("name, size: field required")) };
    let folder_id = ctx.q_int_opt("folder_id")?;
    let st = ctx.st.clone();
    let session = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if !available_for(&st.settings, &session) {
        return Err(ApiError::new(404, "upload is off"));
    }
    let Some(fname) = safe_name(&name) else { return Err(ApiError::new(415, "unsupported file type")) };
    let dest = match folder_id {
        Some(f) => folder_dest(&ctx, &session, f).await?,
        None => auto_dest(&st, &session)?,
    };
    let found = already(&st, &dest, folder_id.is_none(), &fname, size).await?;
    Ok(json_with(&json!({"exists": found}), &NO_STORE))
}

async fn upload(ctx: Ctx, body: Body) -> ApiResult {
    let Some(name) = ctx.q("name") else { return Err(ApiError::unprocessable("name: field required")) };
    if name.chars().count() > 400 {
        return Err(ApiError::unprocessable("name: too long"));
    }
    let folder_id = ctx.q_int_opt("folder_id")?;
    let skip = ctx.q("skip").as_deref() == Some("1");
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let st = ctx.st.clone();
    let s = &st.settings;
    if !available(s) {
        return Err(ApiError::new(404, "upload is off"));
    }
    let session = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let Some(creds) = st.sessions.credentials(&session) else { return Err(ApiError::new(401, "authentication required")) };
    let Some(fname) = safe_name(&name) else { return Err(ApiError::new(415, "unsupported file type")) };
    let dest_dir = match folder_id {
        Some(f) => Some(folder_dest(&ctx, &session, f).await?),
        None => None,
    };
    let size: i64 = ctx.header("content-length").and_then(|v| v.trim().parse().ok()).ok_or_else(|| ApiError::new(411, "length required"))?;
    if size <= 0 {
        return Err(ApiError::new(422, "empty file"));
    }
    if s.upload_max_mb > 0 && size > s.upload_max_mb * 1024 * 1024 {
        return Err(ApiError::new(413, "file too large"));
    }
    // 0.88.0: 개인 폴더(자동 위치 또는 고른 폴더가 개인 폴더)에 올릴 때만 계정 용량 한도를 본다. 공유 폴더는 세지 않는다
    {
        let conn = ctx.db().await?;
        let personal = match folder_id {
            None => true,
            Some(f) => conn.q1("SELECT source_key FROM folders WHERE id = %s", crate::args![f]).await?.and_then(|r| s.source(&r.s(0)).map(|x| x.type_ != "shared")).unwrap_or(false),
        };
        if personal {
            super::quota::check(&conn, s, &session.account, size).await?;
        }
    }
    let Ok(_slot) = SLOTS.try_acquire() else { return Err(ApiError::new(429, "too many uploads").header("Retry-After", "3")) };
    let mut tmp = tempfile::NamedTempFile::new_in(spool_dir(s)).map_err(|_| ApiError::new(500, "internal error"))?;
    let mut got: i64 = 0;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ApiError::new(400, "incomplete body"))?;
        got += chunk.len() as i64;
        if got > size {
            return Err(ApiError::new(413, "body larger than declared"));
        }
        tmp.write_all(&chunk).map_err(|_| ApiError::new(500, "internal error"))?;
    }
    if got != size {
        return Err(ApiError::new(400, "incomplete body"));
    }
    tmp.flush().map_err(|_| ApiError::new(500, "internal error"))?;
    // live=1: 모션 포토(HEIC·JPEG)면 아이폰 라이브 포토 짝(사진 + MOV, 같은 Content Identifier)으로 바꿔 올린다. 모션 포토가 아니면 그대로 올린다
    // 변환은 파일을 메모리에 읽고 ffmpeg 를 부르므로 LIVE_MAX_MB 이하만, 비동기 실행기를 막지 않게 따로 돌린다. 중간 파일은 컨테이너의 /tmp, 결과는 올리기 임시 폴더를 거친다
    let live = if ctx.q("live").as_deref() == Some("1") && media_kind(&fname) == Some("image") && size <= s.live_max_mb.saturating_mul(1024 * 1024) {
        let path = tmp.path().to_path_buf();
        tokio::task::spawn_blocking(move || {
            let b = std::fs::read(path).ok()?;
            livemotion::motion_to_live(&b).map_err(|e| tracing::warn!("live convert failed, uploading as is ({e})")).ok().flatten()
        })
        .await
        .map_err(|_| ApiError::new(500, "internal error"))?
    } else {
        None
    };
    let auto = dest_dir.is_none();
    let dest = match dest_dir {
        Some(d) => d,
        None => auto_dest(&st, &session)?,
    };
    if let Some((heic, mov, _)) = live {
        let ctime = {
            let (b, tz) = (heic.clone(), s.tz());
            tokio::task::spawn_blocking(move || still_capture_time(&b, &tz)).await.ok().flatten()
        };
        let orig_name = name.clone();
        let stem = fname.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| fname.clone());
        // 사진은 받은 형식 그대로다 (HEIC 모션 포토 -> HEIC, JPEG 모션 포토 -> JPG)
        let (ext, ctype) = if heic.starts_with(&[0xFF, 0xD8]) { ("JPG", "image/jpeg") } else { ("HEIC", "image/heic") };
        for k in 0..TRIES {
            let name = |ext: &str| if k == 0 { format!("{stem}.{ext}") } else { numbered(&format!("{stem}.{ext}"), k) };
            let (hn, mn) = (name(ext), name("MOV"));
            // 바꾼 뒤의 크기로 견줘야 해서 라이브 포토 변환은 여기서 건너뛰기를 본다
            if skip && already(&st, &dest, auto, &hn, heic.len() as i64).await? {
                record_live_origin(&st, &orig_name, size, heic.len() as i64, ctime).await;
                return Ok(json_with(&json!({"skipped": true, "name": hn, "folder": dest_label(s)}), &NO_STORE));
            }
            if !put_bytes(&st, &creds, &session.account, &dest, &hn, &heic, ctype, s).await? {
                continue;
            }
            // shortcut: 사진을 올린 뒤 같은 번호의 MOV 가 이미 있으면 사진만 남는다(드묾), 지우는 API 로 되돌리는 것은 아직 없다
            if !put_bytes(&st, &creds, &session.account, &dest, &mn, &mov, "video/quicktime", s).await? {
                continue;
            }
            record_live_origin(&st, &orig_name, size, heic.len() as i64, ctime).await;
            return Ok(json_with(&json!({"name": hn, "live": mn, "folder": dest_label(s)}), &NO_STORE));
        }
        return Err(ApiError::new(409, "name taken"));
    }
    let ctype_h = ctx.header("x-file-type").unwrap_or_default();
    let ctype = if ctype_h.starts_with("image/") || ctype_h.starts_with("video/") {
        ctype_h
    } else if media_kind(&fname) == Some("video") {
        "video/mp4".into()
    } else {
        "image/jpeg".into()
    };
    for k in 0..TRIES {
        let cand = if k == 0 { fname.clone() } else { numbered(&fname, k) };
        match st.dsm.upload(&creds, &session.account, &dest, &cand, tmp.path(), size as u64, &ctype, None).await {
            Ok(true) => return Ok(json_with(&json!({"name": cand, "folder": dest_label(s)}), &NO_STORE)),
            Ok(false) => continue,
            Err(DsmError::SessionExpired) => return Err(ApiError::new(401, "dsm session ended")),
            Err(DsmError::PermissionDenied) => return Err(ApiError::new(403, "no permission to write")),
            Err(e) => {
                tracing::warn!("upload failed ({e})");
                return Err(ApiError::new(502, "dsm unavailable"));
            }
        }
    }
    Err(ApiError::new(409, "name taken"))
}

/// 메모리의 바이트를 임시 파일로 써서 DSM 에 올린다 (true = 올림, false = 같은 이름이 있음)
async fn put_bytes(st: &AppState, c: &DsmCredentials, account: &str, dest: &str, name: &str, bytes: &[u8], ctype: &str, s: &Settings) -> Result<bool, ApiError> {
    let mut f = tempfile::NamedTempFile::new_in(spool_dir(s)).map_err(|_| ApiError::new(500, "internal error"))?;
    f.write_all(bytes).and_then(|_| f.flush()).map_err(|_| ApiError::new(500, "internal error"))?;
    match st.dsm.upload(c, account, dest, name, f.path(), bytes.len() as u64, ctype, None).await {
        Ok(ok) => Ok(ok),
        Err(DsmError::SessionExpired) => Err(ApiError::new(401, "dsm session ended")),
        Err(DsmError::PermissionDenied) => Err(ApiError::new(403, "no permission to write")),
        Err(e) => {
            tracing::warn!("upload failed ({e})");
            Err(ApiError::new(502, "dsm unavailable"))
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dest_match() {
        assert!(super::in_dest("/home/Up/2026-11", "/home/Up/2026-11", None));
        assert!(!super::in_dest("/home/Up/2026-10", "/home/Up/2026-11", None));
        assert!(super::in_dest("/home/Up/2026-10", "/home/Up/2026-11", Some("/home/Up")));
        assert!(!super::in_dest("/home/Upx/2026-10", "/home/Up/2026-11", Some("/home/Up")));
    }
}
