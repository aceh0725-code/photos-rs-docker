//! 0.81.0: 폴더 만들기·지우기.
//! - 만들기: 올릴 폴더 고르기에서. 앱 폴더는 직접, 시놀로지 폴더는 내 DSM 세션으로. 만든 폴더는 바로 목록에 넣는다.
//! - 지우기(안전장치): 맨 위 사진 폴더(homes/<아이디>, photo, library)는 못 지운다. 읽기 전용(:ro)으로 연결된 폴더, 쓰기 권한이 없는 폴더도 못 지운다.
//!   지우기 직전에 폴더 안을 직접 훑어 사진·동영상이 아닌 파일, 링크, 아직 색인되지 않은 사진이 있으면 지우지 않는다 (앱에 보이는 것만 지운다).
//!   앱 폴더는 내 폴더의 #recycle 로 통째로 옮기고, 시놀로지 폴더는 DSM 삭제(휴지통이 켜져 있으면 휴지통으로).
use std::collections::HashSet;
use std::path::Path;

use axum::routing::post;
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Value as J};

use crate::db::RowExt;
use crate::dsm::DsmError;
use crate::sessions::AppSession;
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "no-store")];
const SCAN_MAX: usize = 5000;
static BUSY: std::sync::LazyLock<std::sync::Mutex<HashSet<i64>>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(HashSet::new()));

pub fn routes() -> Router {
    Router::new()
        .route("/api/folders/create", post(create))
        .route("/api/folders/delete/check", post(check))
        .route("/api/folders/delete", post(delete))
        .route("/api/folders/rename", post(rename))
}

/// 새 폴더 이름: 시놀로지·리눅스 모두에서 안전한 이름만. 숨김(.)·시스템(@, #) 이름은 안 된다.
pub fn folder_name_valid(n: &str) -> bool {
    // 앞뒤 공백은 받지 않는다 (화면은 다듬어서 보낸다)
    !n.is_empty()
        && n == n.trim()
        && n.chars().count() <= 100
        && n != "."
        && n != ".."
        && !n.starts_with(['.', '@', '#'])
        && !n.ends_with(['.', ' '])
        && !n.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}

pub(super) struct Target {
    pub(super) key: String,
    pub(super) rel: String,
    pub(super) local_root: String,
    pub(super) dsm_path: String,
    pub(super) source_local: bool,
}

pub(super) async fn target(ctx: &Ctx, s: &AppSession, folder_id: i64) -> ApiResult<Target> {
    let conn = ctx.db().await?;
    let Some(row) = conn.q1("SELECT source_key, relative_path FROM folders WHERE id = %s AND missing_at IS NULL", crate::args![folder_id]).await? else {
        return Err(ApiError::not_found());
    };
    if !ctx.st.authz.can_read_folder(&conn, s, folder_id).await {
        return Err(ApiError::not_found());
    }
    let (key, rel) = (row.s(0), row.s(1));
    let Some(src) = ctx.st.settings.source(&key).filter(|x| !x.dsm_path.is_empty()) else { return Err(ApiError::not_found()) };
    let dsm_path = crate::authz::dsm_folder_path(src, rel.trim_matches('/'));
    if dsm_path.is_empty() {
        return Err(ApiError::not_found());
    }
    Ok(Target { key, rel, local_root: src.root.clone(), dsm_path, source_local: src.local })
}

fn body_obj(b: &Bytes) -> ApiResult<serde_json::Map<String, J>> {
    Ok(parse_json_body(b)?.as_object().cloned().unwrap_or_default())
}

async fn create(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let o = body_obj(&body)?;
    let parent = o.get("parent_id").and_then(|v| v.as_i64()).ok_or_else(|| ApiError::unprocessable("parent_id: field required"))?;
    let name = o.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !folder_name_valid(&name) {
        return Err(ApiError::new(422, "invalid folder name"));
    }
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    let t = target(&ctx, &s, parent).await?;
    match ctx.st.dsm.create_folder(&creds, &s.account, &t.dsm_path, &name).await {
        Ok(()) => {}
        Err(DsmError::SessionExpired) => return Err(ApiError::new(401, "dsm session ended")),
        Err(DsmError::PermissionDenied) => return Err(ApiError::new(403, "no permission to write")),
        Err(e) if e.to_string().contains("exists") => return Err(ApiError::new(409, "folder exists")),
        Err(e) => {
            tracing::warn!("create folder failed ({e})");
            return Err(ApiError::new(502, "could not create folder"));
        }
    }
    let rel = if t.rel.is_empty() { name.clone() } else { format!("{}/{name}", t.rel) };
    let conn = ctx.db().await?;
    let id = crate::worker::sync::ensure_folder(&conn, &t.key, &rel).await.map_err(|_| ApiError::new(500, "internal error"))?;
    let _ = crate::jobs::enqueue(
        &conn,
        "sync_dir",
        &format!("sync_dir:{}:{rel}", t.key),
        json!({"source_key": t.key, "relative_path": rel}),
        crate::jobs::Enq { priority: crate::worker::sync::SCAN_JOB_PRIORITY, ..Default::default() },
    )
    .await;
    super::folders::reset_cache();
    tracing::info!("folder created by {}: {}:{rel}", s.account, t.key);
    Ok(json_with(&json!({"id": id, "name": name}), &NO_STORE))
}

/// 폴더 안을 훑은 결과
#[derive(Default)]
struct Scan {
    media: i64,
    other: Vec<String>,
    links: i64,
    too_many: bool,
}

/// 링크를 따라가지 않고 훑는다. 시놀로지가 만드는 @eaDir 와 .DS_Store 같은 숨김 파일은 괜찮다(사진과 함께 지워져도 된다).
fn scan(dir: &Path) -> std::io::Result<Scan> {
    let mut out = Scan::default();
    let mut stack = vec![dir.to_path_buf()];
    let mut n = 0usize;
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            n += 1;
            if n > SCAN_MAX {
                out.too_many = true;
                return Ok(out);
            }
            let name = e.file_name().to_string_lossy().to_string();
            let ft = e.file_type()?;
            if ft.is_symlink() {
                out.links += 1;
                continue;
            }
            if ft.is_dir() {
                if crate::filters::IGNORED_DIR_NAMES.contains(&name.as_str()) || name.starts_with('.') {
                    continue;
                }
                stack.push(e.path());
            } else if crate::filters::is_media(&name) && !name.starts_with('.') {
                out.media += 1;
            } else if !name.starts_with('.') && !["Thumbs.db", "desktop.ini"].contains(&name.as_str()) {
                if out.other.len() < 5 {
                    out.other.push(name);
                } else {
                    out.other.push(String::new());
                }
            }
        }
    }
    Ok(out)
}

/// 지워도 되는지 판정: (가능, 이유 코드, 사진·동영상 수, 진단)
async fn judge(ctx: &Ctx, s: &AppSession, folder_id: i64) -> ApiResult<(bool, &'static str, i64, J, Target)> {
    let t = target(ctx, s, folder_id).await?;
    let ents: HashSet<i64> = super::folders::entry_rows(&ctx.st, s, None).await?.into_iter().map(|(r, _, _)| r.id).collect();
    if ents.contains(&folder_id) || t.rel.is_empty() {
        return Ok((false, "top", 0, json!({}), t));
    }
    if !t.source_local && super::delete::mounted_ro(&t.local_root) {
        return Ok((false, "read_only_mount", 0, json!({"root": t.local_root}), t));
    }
    let Some(creds) = ctx.st.sessions.credentials(s) else { return Err(ApiError::new(401, "authentication required")) };
    let parent = t.dsm_path.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
    let (wp, _) = ctx.st.dsm.write_info(&creds, &s.account, &parent).await;
    let (wf, raw) = ctx.st.dsm.write_info(&creds, &s.account, &t.dsm_path).await;
    if wp == Some(false) || wf == Some(false) {
        return Ok((false, "denied", 0, json!({"parent_write": wp, "folder_write": wf, "dsm_item": raw}), t));
    }
    // 0.81.0: 폴더 자체의 쓰기 권한을 모르면 DSM 에 물어보고, 권한 오류로 거절하면 막는다 (사진 삭제와 같은 방식).
    // 폴더 삭제는 사진 삭제보다 크니, 폴더와 상위 폴더 모두 권한을 모르면 지우지 않는다.
    let mut cp = J::Null;
    if wf.is_none() && !t.source_local {
        cp = ctx.st.dsm.check_permission_raw(&creds, &t.dsm_path).await;
        let code = cp.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_i64());
        if cp.get("success") == Some(&J::Bool(false)) && code.map(|c| [105, 407, 414, 1100, 1101, 1102, 1103, 1104].contains(&c)).unwrap_or(false) {
            return Ok((false, "denied", 0, json!({"parent_write": wp, "folder_write": wf, "dsm_item": raw, "check_permission": cp}), t));
        }
        if wp.is_none() {
            return Ok((false, "unknown_write", 0, json!({"parent_write": wp, "folder_write": wf, "dsm_item": raw, "check_permission": cp}), t));
        }
    }
    // 폴더 안을 직접 훑는다 (사용자가 지우려 할 때만 디스크를 읽는다)
    let local = if t.source_local {
        ctx.st.dsm.local().and_then(|l| l.real_dir(&s.account, &t.dsm_path))
    } else {
        crate::worker::full_path(ctx.st.settings.source(&t.key).unwrap(), &t.rel).ok()
    };
    let Some(local) = local.filter(|p| p.is_dir()) else { return Ok((false, "not_found", 0, json!({}), t)) };
    let sc = tokio::task::spawn_blocking(move || scan(&local)).await.map_err(|_| ApiError::new(500, "internal error"))?.map_err(|_| ApiError::new(500, "could not read folder"))?;
    let conn = ctx.db().await?;
    let like = format!("{}/%", super::folders::like(&t.rel));
    let indexed = conn
        .q1("SELECT count(*) FROM assets WHERE source_key = %s AND relative_path LIKE %s AND status <> 'missing'", crate::args![t.key.clone(), like])
        .await?
        .map(|r| r.i64(0))
        .unwrap_or(0);
    let diag = json!({"media_on_disk": sc.media, "indexed": indexed, "other_files": sc.other.iter().filter(|x| !x.is_empty()).collect::<Vec<_>>(), "other_count": sc.other.len(), "links": sc.links, "too_many": sc.too_many});
    let why = if sc.too_many {
        "too_many"
    } else if !sc.other.is_empty() {
        "other_files"
    } else if sc.links > 0 {
        "links"
    } else if sc.media > indexed {
        "not_indexed"
    } else {
        ""
    };
    Ok((why.is_empty(), why, sc.media, diag, t))
}

fn folder_id_of(b: &Bytes) -> ApiResult<i64> {
    body_obj(b)?.get("folder_id").and_then(|v| v.as_i64()).ok_or_else(|| ApiError::unprocessable("folder_id: field required"))
}

async fn check(ctx: Ctx, body: Bytes) -> ApiResult {
    let fid = folder_id_of(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let (ok, why, n, diag, _) = judge(&ctx, &s, fid).await?;
    Ok(json_with(&json!({"ok": ok, "reason": why, "media": n, "diag": diag}), &NO_STORE))
}

async fn delete(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let o = body_obj(&body)?;
    let fid = o.get("folder_id").and_then(|v| v.as_i64()).ok_or_else(|| ApiError::unprocessable("folder_id: field required"))?;
    // 확인 창에서 본 사진 수와 지금 수가 다르면(그 사이에 바뀌었다) 지우지 않는다
    let expect = o.get("media").and_then(|v| v.as_i64()).ok_or_else(|| ApiError::unprocessable("media: field required"))?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    {
        let mut b = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if !b.insert(fid) {
            return Err(ApiError::new(409, "already deleting"));
        }
    }
    struct Rel(i64);
    impl Drop for Rel {
        fn drop(&mut self) {
            BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
        }
    }
    let _rel = Rel(fid);
    let (ok, why, n, _, t) = judge(&ctx, &s, fid).await?;
    if !ok {
        return Err(ApiError::new(if why == "denied" || why == "read_only_mount" || why == "top" { 403 } else { 409 }, why));
    }
    if n != expect {
        return Err(ApiError::new(409, "changed"));
    }
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    match ctx.st.dsm.delete_folder(&creds, &s.account, &t.dsm_path).await {
        Ok(()) => {}
        Err(DsmError::SessionExpired) => return Err(ApiError::new(401, "dsm session ended")),
        Err(DsmError::PermissionDenied) => return Err(ApiError::new(403, "denied")),
        Err(e) => {
            tracing::warn!("folder delete failed ({e})");
            return Err(ApiError::new(502, "failed"));
        }
    }
    let conn = ctx.db().await?;
    let like = format!("{}/%", super::folders::like(&t.rel));
    conn.exec("UPDATE assets SET status = 'missing', updated_at = now() WHERE source_key = %s AND relative_path LIKE %s AND status <> 'missing'", crate::args![t.key.clone(), like.clone()]).await?;
    conn.exec("UPDATE folders SET missing_at = now() WHERE source_key = %s AND (relative_path = %s OR relative_path LIKE %s) AND missing_at IS NULL", crate::args![t.key.clone(), t.rel.clone(), like]).await?;
    super::folders::reset_cache();
    super::albums::reset_cache();
    tracing::info!("folder deleted by {}: {}:{} ({n} media)", s.account, t.key, t.rel);
    Ok(json_with(&json!({"deleted": true, "media": n}), &NO_STORE))
}

/// 0.82.0: 그 경로(폴더면 그 아래 전부)에 남은 "지워진" 기록(사라진 폴더, missing 사진)을 앱이 훑지 않는 경로(.gone/<id>/...)로 비켜 둔다.
/// 기록은 지우지 않는다 (즐겨찾기·앨범 기록이 그대로 남는다). 이름 바꾸기·옮기기로 살아 있는 사진이 그 경로를 쓸 때만 부른다.
pub(super) async fn set_aside_stale(conn: &crate::db::Db, key: &str, rel: &str, folder: bool) -> anyhow::Result<()> {
    let sub = format!("{rel}/");
    conn.exec(
        "UPDATE assets SET relative_path = '.gone/' || id::text || '/' || relative_path \
         WHERE source_key = %s AND status = 'missing' AND (relative_path = %s OR (%s AND starts_with(relative_path, %s)))",
        crate::args![key, rel, folder, sub.clone()],
    )
    .await?;
    if folder {
        conn.exec(
            "UPDATE folders SET relative_path = '.gone/' || id::text || '/' || relative_path \
             WHERE source_key = %s AND missing_at IS NOT NULL AND (relative_path = %s OR starts_with(relative_path, %s))",
            crate::args![key, rel, sub],
        )
        .await?;
    }
    Ok(())
}

/// 0.82.0: 폴더 이름 바꾸기. 지우기와 같은 막음: 맨 위 사진 폴더, 읽기 전용(:ro) 연결, 쓰기 권한 없음(폴더·상위 폴더).
/// 같은 이름이 이미 있으면 바꾸지 않는다. 바꾼 뒤 DB 의 폴더·사진 경로를 바로 새 이름으로 고친다(폴더 id·사진 id 가 그대로라 즐겨찾기·앨범·태그가 유지된다).
async fn rename(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let o = body_obj(&body)?;
    let fid = o.get("folder_id").and_then(|v| v.as_i64()).ok_or_else(|| ApiError::unprocessable("folder_id: field required"))?;
    let name = o.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !folder_name_valid(&name) {
        return Err(ApiError::new(422, "invalid folder name"));
    }
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    {
        let mut b = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if !b.insert(fid) {
            return Err(ApiError::new(409, "busy"));
        }
    }
    struct Rel(i64);
    impl Drop for Rel {
        fn drop(&mut self) {
            BUSY.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
        }
    }
    let _rel = Rel(fid);
    let t = target(&ctx, &s, fid).await?;
    let ents: HashSet<i64> = super::folders::entry_rows(&ctx.st, &s, None).await?.into_iter().map(|(r, _, _)| r.id).collect();
    if ents.contains(&fid) || t.rel.is_empty() {
        return Err(ApiError::new(403, "top"));
    }
    if !t.source_local && super::delete::mounted_ro(&t.local_root) {
        return Err(ApiError::new(403, "read_only_mount"));
    }
    let (parent_rel, old) = t.rel.rsplit_once('/').unwrap_or(("", t.rel.as_str()));
    if old == name {
        return Ok(json_with(&json!({"renamed": false, "name": name}), &NO_STORE));
    }
    let parent = t.dsm_path.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
    let (wp, _) = ctx.st.dsm.write_info(&creds, &s.account, &parent).await;
    let (wf, _) = ctx.st.dsm.write_info(&creds, &s.account, &t.dsm_path).await;
    if wp == Some(false) || wf == Some(false) {
        return Err(ApiError::new(403, "denied"));
    }
    if wf.is_none() && !t.source_local {
        let cp = ctx.st.dsm.check_permission_raw(&creds, &t.dsm_path).await;
        let code = cp.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_i64());
        if cp.get("success") == Some(&J::Bool(false)) && code.map(|c| [105, 407, 414, 1100, 1101, 1102, 1103, 1104].contains(&c)).unwrap_or(false) {
            return Err(ApiError::new(403, "denied"));
        }
    }
    match ctx.st.dsm.rename_path(&creds, &s.account, &t.dsm_path, &name).await {
        Ok(()) => {}
        Err(DsmError::SessionExpired) => return Err(ApiError::new(401, "dsm session ended")),
        Err(DsmError::PermissionDenied) => return Err(ApiError::new(403, "denied")),
        Err(e) if e.to_string().contains("exists") => return Err(ApiError::new(409, "exists")),
        Err(e) => {
            tracing::warn!("folder rename failed ({e})");
            return Err(ApiError::new(502, "failed"));
        }
    }
    // DSM 이 성공이라고 해도 실제로 바뀌었는지 본다 (새 이름의 폴더가 있고 예전 이름이 없을 때만 DB 를 고친다)
    let new_dsm = format!("{parent}/{name}");
    match ctx.st.dsm.stat_paths(&creds, &s.account, &[new_dsm, t.dsm_path.clone()]).await {
        Ok(v) if v.first().cloned().flatten().map(|x| x.0) == Some(true) && v.get(1).map(|x| x.is_none()).unwrap_or(false) => {}
        r => {
            tracing::warn!("folder rename: result not as expected ({:?})", r.map(|v| v.len()));
            return Err(ApiError::new(502, "failed"));
        }
    }
    let new_rel = if parent_rel.is_empty() { name.clone() } else { format!("{parent_rel}/{name}") };
    let mut conn = ctx.db().await?;
    // 새 경로에 지워진 폴더·사진의 기록만 있으면 옆으로 비켜 둔다(살아 있는 사진의 id 를 지키려고).
    // 살아 있는 기록이 있으면(색인이 먼저 본 경우) DB 를 직접 고치지 않고 색인(옮긴 파일 알아보기)에 맡긴다.
    set_aside_stale(&conn, &t.key, &new_rel, true).await.map_err(|_| ApiError::new(500, "internal error"))?;
    let busy = conn
        .q1(
            "SELECT 1 FROM folders WHERE source_key = %s AND missing_at IS NULL AND (relative_path = %s OR starts_with(relative_path, %s)) \
             UNION ALL SELECT 1 FROM assets WHERE source_key = %s AND status <> 'missing' AND starts_with(relative_path, %s) LIMIT 1",
            crate::args![t.key.clone(), new_rel.clone(), format!("{new_rel}/"), t.key.clone(), format!("{new_rel}/")],
        )
        .await?
        .is_some();
    if !busy {
        let (key, old_rel, nr) = (t.key.clone(), t.rel.clone(), new_rel.clone());
        crate::tx!(conn, {
            conn.exec(
                "UPDATE folders SET relative_path = %s || substr(relative_path, char_length(%s) + 1) \
                 WHERE source_key = %s AND (relative_path = %s OR starts_with(relative_path, %s))",
                crate::args![nr.clone(), old_rel.clone(), key.clone(), old_rel.clone(), format!("{old_rel}/")],
            )
            .await?;
            conn.exec(
                "UPDATE assets SET relative_path = %s || substr(relative_path, char_length(%s) + 1), updated_at = now() \
                 WHERE source_key = %s AND starts_with(relative_path, %s)",
                crate::args![nr.clone(), old_rel.clone(), key.clone(), format!("{old_rel}/")],
            )
            .await?;
            Ok(())
        })
        .map_err(|_| ApiError::new(500, "internal error"))?;
    }
    for rel in [new_rel.clone(), parent_rel.to_string()] {
        let _ = crate::jobs::enqueue(
            &conn,
            "sync_dir",
            &format!("sync_dir:{}:{rel}", t.key),
            json!({"source_key": t.key, "relative_path": rel}),
            crate::jobs::Enq { priority: crate::worker::sync::SCAN_JOB_PRIORITY, ..Default::default() },
        )
        .await;
    }
    super::folders::reset_cache();
    super::albums::reset_cache();
    tracing::info!("folder renamed by {}: {}:{} -> {name} (db {})", s.account, t.key, t.rel, if busy { "left to sync" } else { "updated" });
    Ok(json_with(&json!({"renamed": true, "name": name}), &NO_STORE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(folder_name_valid("2026 여행"));
        assert!(folder_name_valid("Trip (1)"));
        for bad in ["", " ", ".", "..", ".hidden", "@eaDir", "#recycle", "a/b", "a\\b", "a:b", "a*", "a?", "a\"", "a<", "a|", "end.", "end "] {
            assert!(!folder_name_valid(bad), "{bad}");
        }
    }

    #[test]
    fn scan_flags_non_media_and_links() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("a/@eaDir/x")).unwrap();
        std::fs::write(d.path().join("a/1.jpg"), b"x").unwrap();
        std::fs::write(d.path().join("a/@eaDir/x/t.jpg"), b"x").unwrap();
        std::fs::write(d.path().join(".DS_Store"), b"x").unwrap();
        let s = scan(d.path()).unwrap();
        assert_eq!((s.media, s.other.len(), s.links), (1, 0, 0));
        std::fs::write(d.path().join("a/notes.pdf"), b"x").unwrap();
        std::os::unix::fs::symlink(d.path().join("a/1.jpg"), d.path().join("l.jpg")).unwrap();
        let s = scan(d.path()).unwrap();
        assert_eq!((s.media, s.other.len(), s.links), (1, 1, 1));
    }
}
