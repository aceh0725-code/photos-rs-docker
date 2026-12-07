//! 0.80.0: 여러 장 선택의 "삭제". 파일을 실제로 지운다.
//! - 확인(check): 고른 사진이 들어 있는 폴더마다 쓰기 권한을 본다. 하나라도 확실히 쓸 수 없으면 ok=false (화면은 삭제를 회색으로).
//! - 삭제: 시놀로지 폴더는 내 DSM 세션으로 File Station 삭제(공유 폴더 휴지통이 켜져 있으면 휴지통으로), 앱 폴더는 내 폴더의 #recycle 로 옮긴다.
//!   라이브 포토의 짝 MOV 도 함께 지운다. 지운 사진은 바로 목록에서 빠진다(status = missing).
use std::collections::{HashMap, HashSet};

use axum::routing::post;
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Value as J};
use uuid::Uuid;

use crate::db::RowExt;
use crate::dsm::{DsmError, Ident};
use crate::sessions::AppSession;
use crate::web::*;

/// 0.85.4: 500 → 20000 (사용자 요청. 변환도 이 목록 읽기를 같이 쓴다)
const MAX_IDS: usize = 20000;
/// 지우는 중인 사진: 같은 사진을 두 요청이 동시에 지우지 않게 (두 번 눌림, 두 기기)
static BUSY: std::sync::LazyLock<std::sync::Mutex<HashSet<Uuid>>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(HashSet::new()));

pub(super) struct Claim(Vec<Uuid>);
impl Claim {
    pub(super) fn take(ids: &[Uuid]) -> Option<Claim> {
        let mut b = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if ids.iter().any(|i| b.contains(i)) {
            return None;
        }
        b.extend(ids.iter().copied());
        Some(Claim(ids.to_vec()))
    }
}
impl Drop for Claim {
    fn drop(&mut self) {
        let mut b = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        for i in &self.0 {
            b.remove(i);
        }
    }
}
const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "no-store")];

pub fn routes() -> Router {
    Router::new().route("/api/assets/delete/check", post(check)).route("/api/assets/delete", post(delete))
}

/// 0.82.4: 확인표. check 가 "지워도 된다"고 답할 때만 이 사용자·이 사진 묶음·2분짜리로 서명해서 준다.
/// delete 는 같은 묶음의 확인표가 있어야 하고, 한 번 쓰면 다시 쓸 수 없다 (늦게 도착한 요청·되풀이된 요청·다른 사진 목록은 거절).
const TICKET_TTL_SECS: i64 = 120;
static USED_TICKETS: std::sync::LazyLock<std::sync::Mutex<HashMap<String, i64>>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

fn ticket_msg(kind: &str, uid: i64, ids: &[Uuid], exp: i64, nonce: &str) -> Vec<u8> {
    let mut v: Vec<Uuid> = ids.to_vec();
    v.sort();
    v.dedup();
    let list: Vec<String> = v.iter().map(|u| u.to_string()).collect();
    format!("{kind}-ticket|{uid}|{exp}|{nonce}|{}", list.join(",")).into_bytes()
}

/// nonce: 확인표마다 다른 값 (같은 사진을 같은 초에 두 번 확인해도 서로 다른 확인표가 되어, 한 번만 쓰는 규칙에 걸리지 않는다)
fn make_ticket(secret: &str, uid: i64, ids: &[Uuid], now: i64, nonce: &str) -> String {
    make_ticket_for("delete", secret, uid, ids, now, nonce)
}

/// kind: 확인표가 허락하는 동작 (삭제 확인표로 변환을 할 수 없고, 그 반대도)
pub(super) fn make_ticket_for(kind: &str, secret: &str, uid: i64, ids: &[Uuid], now: i64, nonce: &str) -> String {
    let exp = now + TICKET_TTL_SECS;
    format!("{exp}.{nonce}.{}", crate::util::hmac_hex(secret.as_bytes(), &ticket_msg(kind, uid, ids, exp, nonce)))
}

/// 서명·사진 묶음·사용자·만료를 본다 (한 번만 쓰는 것은 부르는 쪽이 따로 막는다)
fn verify_ticket(secret: &str, uid: i64, ids: &[Uuid], ticket: &str, now: i64) -> Result<i64, &'static str> {
    verify_ticket_for("delete", secret, uid, ids, ticket, now)
}

pub(super) fn verify_ticket_for(kind: &str, secret: &str, uid: i64, ids: &[Uuid], ticket: &str, now: i64) -> Result<i64, &'static str> {
    let mut parts = ticket.splitn(3, '.');
    let (Some(exp_s), Some(nonce), Some(sig)) = (parts.next(), parts.next(), parts.next()) else { return Err("confirmation required") };
    let Ok(exp) = exp_s.parse::<i64>() else { return Err("confirmation required") };
    if nonce.is_empty() || nonce.len() > 64 {
        return Err("confirmation required");
    }
    let want = crate::util::hmac_hex(secret.as_bytes(), &ticket_msg(kind, uid, ids, exp, nonce));
    if !crate::util::ct_eq(&want, sig) {
        return Err("confirmation required");
    }
    if now > exp {
        return Err("confirmation expired");
    }
    Ok(exp)
}

pub(super) fn use_ticket(ticket: &str, exp: i64, now: i64) -> bool {
    let mut u = USED_TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    u.retain(|_, e| *e >= now);
    u.insert(ticket.to_string(), exp).is_none()
}

pub(super) struct Item {
    /// 0.80.4: 이 앱 컨테이너에 읽기 전용(ro)으로 연결된 폴더의 사진. DSM 이 쓸 수 있다고 해도 앱에서는 지우지 않는다.
    pub(super) ro: bool,
    pub(super) id: Uuid,
    pub(super) folder: String,
    pub(super) file: String,
    pub(super) size: i64,
    /// 색인한 수정 시각(나노초). 지우기 전 점검에서 DSM 이 알려 주는 시각과 맞춰 본다
    pub(super) mtime_ns: Option<i64>,
    pub(super) pair: Option<(Uuid, String, i64)>,
    pub(super) pair_mtime_ns: Option<i64>,
}

/// 색인에 있는 파일 경로가 안전한 모양인가: 상대 경로, 빈 칸·./.. 없음, 마지막 이름 = 파일 이름 칸, 사진·동영상 확장자
fn rel_ok(rel: &str, filename: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('/')
        && !rel.contains(['\0', '*', '?'])
        && rel.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
        && rel.rsplit('/').next() == Some(filename)
        && super::upload::safe_name(filename).as_deref() == Some(filename)
}

pub(super) fn ids_of(body: &Bytes) -> ApiResult<Vec<Uuid>> {
    let body = parse_json_body(body)?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Some(J::Array(a)) = body.get("ids").or_else(|| body.get("asset_ids")) {
        for x in a {
            if let Some(u) = x.as_str().and_then(parse_uuid_lenient) {
                if seen.insert(u) {
                    out.push(u);
                }
            }
        }
    }
    if out.is_empty() {
        return Err(ApiError::new(422, "nothing to do"));
    }
    if out.len() > MAX_IDS {
        return Err(ApiError::new(413, "too many"));
    }
    Ok(out)
}

/// 내가 볼 수 있는 사진만, 각 사진의 (폴더 경로, 파일 경로, 짝 MOV)
pub(super) async fn items(ctx: &Ctx, s: &AppSession, ids: &[Uuid]) -> ApiResult<Vec<Item>> {
    Ok(items_why(ctx, s, ids).await?.0)
}

/// items 와 같고, 목록에서 빠진 사진의 까닭도 돌려준다 (id, 까닭, 파일 이름). 까닭: not_found(색인에 없음·지워짐·사진 아님) folder(볼 수 없는 폴더) source(NAS 경로를 모르는 소스) size(색인된 크기 없음) name(이름·경로가 안전한 모양이 아님)
pub(super) async fn items_why(ctx: &Ctx, s: &AppSession, ids: &[Uuid]) -> ApiResult<(Vec<Item>, Vec<(Uuid, &'static str, String)>)> {
    let conn = ctx.db().await?;
    let rows = conn
        .q(
            // 짝 MOV 는 그 사진이 가리키는 바로 그 영상 하나만: 같은 소스, 같은 폴더, 동영상, 숨긴 짝(motion_hidden)일 때
            "SELECT a.id, a.folder_id, a.source_key, a.relative_path, v.id, v.relative_path, a.filename, a.file_size, v.filename, v.file_size, a.mtime_ns, v.mtime_ns FROM assets a \
             LEFT JOIN assets v ON a.motion_source = 'sidecar_file' AND v.id = a.motion_asset_id AND v.source_key = a.source_key \
                  AND v.folder_id = a.folder_id AND v.media_type = 'video' AND v.motion_hidden AND v.status IN ('active', 'processing') \
             WHERE a.id = ANY(%s::uuid[]) AND a.status IN ('active', 'processing') AND a.media_type IN ('image', 'video')",
            crate::args![ids.to_vec()],
        )
        .await?;
    let mut ok: HashMap<i64, bool> = HashMap::new();
    let mut out = Vec::new();
    let mut drops: Vec<(Uuid, &'static str, String)> = Vec::new();
    let found: HashSet<Uuid> = rows.iter().map(|r| r.uuid(0)).collect();
    for id in ids {
        if !found.contains(id) {
            drops.push((*id, "not_found", String::new()));
        }
    }
    for r in rows {
        let fid = r.i64(1);
        if !ok.contains_key(&fid) {
            let v = ctx.st.authz.can_read_folder(&conn, s, fid).await;
            ok.insert(fid, v);
        }
        if !ok[&fid] {
            drops.push((r.uuid(0), "folder", r.s(6)));
            continue;
        }
        let Some(src) = ctx.st.settings.source(&r.s(2)).filter(|x| !x.dsm_path.is_empty()) else {
            drops.push((r.uuid(0), "source", r.s(6)));
            continue;
        };
        let rel = r.s(3);
        let Some(size) = r.oi64(7).filter(|n| *n > 0) else {
            drops.push((r.uuid(0), "size", r.s(6)));
            continue;
        };
        if !rel_ok(&rel, &r.s(6)) {
            drops.push((r.uuid(0), "name", r.s(6)));
            continue;
        }
        let file = crate::authz::dsm_folder_path(src, &rel);
        let Some(i) = file.rfind('/').filter(|i| *i > 0) else {
            drops.push((r.uuid(0), "name", r.s(6)));
            continue;
        };
        let pair = match (r.ouuid(4), r.os(5), r.os(8), r.oi64(9)) {
            (Some(v), Some(vr), Some(vf), Some(vs)) if vs > 0 && rel_ok(&vr, &vf) && vr.rsplit_once('/').map(|x| x.0) == rel.rsplit_once('/').map(|x| x.0) => {
                Some((v, crate::authz::dsm_folder_path(src, &vr), vs)).filter(|(_, p, _)| !p.is_empty())
            }
            _ => None,
        };
        out.push(Item { ro: !src.local && mounted_ro(&src.root), id: r.uuid(0), folder: file[..i].to_string(), file, size, mtime_ns: r.oi64(10), pair, pair_mtime_ns: r.oi64(11) });
    }
    Ok((out, drops))
}

/// 그 폴더가 이 컨테이너에 읽기 전용으로 붙어 있는가 (docker compose 의 :ro). 확인할 수 없으면 읽기 전용으로 본다.
pub fn mounted_ro(root: &str) -> bool {
    let Ok(c) = std::ffi::CString::new(root) else { return true };
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut v) } != 0 {
        return true;
    }
    (v.f_flag & libc::ST_RDONLY) != 0
}

/// 폴더마다 쓰기 권한: (막힌 폴더, 모르는 폴더, 진단용 근거)
/// 1) DSM 이 알려 주는 공유 폴더 권한(RW/RO)·ACL 쓰기 권한(write_info, 업로드 폴더 고르기와 같은 판정)
/// 2) 그걸로 모르면 DSM CheckPermission(쓰기)을 묻고, 권한 오류로 거절하면 막힌 것으로 본다 (성공 답은 믿지 않는다: 읽기 전용 공유 폴더에도 성공을 준 적이 있다)
pub(super) async fn rights(ctx: &Ctx, s: &AppSession, its: &[Item]) -> ApiResult<(HashSet<String>, HashSet<String>, Vec<J>)> {
    let Some(creds) = ctx.st.sessions.credentials(s) else { return Err(ApiError::new(401, "authentication required")) };
    let folders: HashSet<&str> = its.iter().map(|i| i.folder.as_str()).collect();
    let (mut bad, mut unk, mut why) = (HashSet::new(), HashSet::new(), Vec::new());
    let ro_folders: HashSet<&str> = its.iter().filter(|i| i.ro).map(|i| i.folder.as_str()).collect();
    for f in folders {
        if ro_folders.contains(f) {
            bad.insert(f.to_string());
            why.push(json!({"folder": f, "write": false, "mounted_read_only": true}));
            continue;
        }
        let (w, raw) = ctx.st.dsm.write_info(&creds, &s.account, f).await;
        let mut w2 = w;
        let mut cp = J::Null;
        if w.is_none() && !f.starts_with(crate::config::LIB_PREFIX) {
            cp = ctx.st.dsm.check_permission_raw(&creds, f).await;
            let code = cp.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_i64());
            if cp.get("success") == Some(&J::Bool(false)) && code.map(|c| [105, 407, 414, 1100, 1101, 1102, 1103, 1104].contains(&c)).unwrap_or(false) {
                w2 = Some(false);
            }
        }
        match w2 {
            Some(false) => {
                bad.insert(f.to_string());
            }
            None => {
                unk.insert(f.to_string());
            }
            _ => {}
        }
        why.push(json!({"folder": f, "write": w2, "dsm_item": raw, "check_permission": cp}));
    }
    Ok((bad, unk, why))
}

async fn check(ctx: Ctx, body: Bytes) -> ApiResult {
    let ids = ids_of(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if !ctx.st.settings.delete_enabled {
        return Ok(json_with(&json!({"ok": false, "disabled": true, "total": ids.len(), "denied": 0, "unknown": 0, "unknown_write": 0, "read_only_mount": 0, "folders": []}), &NO_STORE));
    }
    let (mut its, drops) = items_why(&ctx, &s, &ids).await?;
    // 0.82.4: 컨테이너에 읽기 전용(:ro)으로 붙어 있어도 지울 수 있다. 시놀로지 폴더는 마운트가 아니라 내 DSM 세션으로 지우고,
    // DSM 이 그 사용자의 쓰기 권한을 판정한다 (아래 rights). 폴더 이름 바꾸기·옮기기·폴더 삭제는 예전 규칙(:ro 면 막음) 그대로.
    for i in its.iter_mut() {
        i.ro = false;
    }
    let (bad, unk, why) = rights(&ctx, &s, &its).await?;
    let denied = its.iter().filter(|i| bad.contains(&i.folder)).count();
    let unknown_write = its.iter().filter(|i| unk.contains(&i.folder)).count();
    let missing = ids.len() - its.len();
    let ok = denied == 0 && missing == 0 && !its.is_empty();
    let mut out = json!({"ok": ok, "total": ids.len(), "denied": denied, "unknown": missing, "unknown_write": unknown_write, "read_only_mount": 0, "folders": why});
    // 0.82.6: 목록에서 빠진 사진이 있으면 까닭과 파일 이름(최대 5개)을 알려 준다 (예전에는 "지울 수 없는 사진이 섞여 있어요" 뿐이라 까닭을 알 수 없었다)
    if !drops.is_empty() {
        let mut by: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for d in &drops {
            *by.entry(d.1).or_default() += 1;
        }
        out["unknown_why"] = json!(by);
        out["unknown_names"] = json!(drops.iter().take(5).map(|d| json!({"why": d.1, "name": d.2})).collect::<Vec<_>>());
        tracing::info!("delete check by {}: {} photos left out ({:?})", s.account, drops.len(), by);
    }
    if ok {
        out["ticket"] = json!(make_ticket(&ctx.st.settings.session_secret, s.user_id, &ids, chrono::Utc::now().timestamp(), &Uuid::new_v4().simple().to_string()));
    }
    Ok(json_with(&out, &NO_STORE))
}

/// 0.85.4: 장수가 많으면 오래 걸려 앱·프록시가 먼저 끊을 수 있다. 끊겨도 하던 일(지우기·색인 정리)을 중간에 멈추지 않게 따로 돌린다.
async fn delete(ctx: Ctx, body: Bytes) -> ApiResult {
    tokio::spawn(delete_run(ctx, body)).await.map_err(|_| ApiError::new(500, "internal error"))?
}

async fn delete_run(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let ids = ids_of(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if !ctx.st.settings.delete_enabled {
        return Err(ApiError::new(403, "deletion disabled"));
    }
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    // 확인표: 방금 check 가 "지워도 된다"고 답한 바로 그 사진 묶음이어야 하고, 한 번만 쓸 수 있다
    let ticket = parse_json_body(&body).ok().and_then(|b| b.get("ticket").and_then(|t| t.as_str()).map(|t| t.to_string())).unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let exp = verify_ticket(&ctx.st.settings.session_secret, s.user_id, &ids, &ticket, now).map_err(|e| ApiError::new(403, e))?;
    if !use_ticket(&ticket, exp, now) {
        return Err(ApiError::new(403, "confirmation required"));
    }
    let Some(_claim) = Claim::take(&ids) else { return Err(ApiError::new(409, "already deleting")) };
    let mut its = items(&ctx, &s, &ids).await?;
    if its.len() != ids.len() {
        return Err(ApiError::new(409, "some photos cannot be deleted"));
    }
    for i in its.iter_mut() {
        i.ro = false; // 위 check 와 같은 이유 (:ro 마운트는 시놀로지 폴더 삭제를 막지 않는다)
    }
    let (bad, _, _) = rights(&ctx, &s, &its).await?;
    if its.iter().any(|i| bad.contains(&i.folder)) {
        return Err(ApiError::new(403, "no permission to delete"));
    }
    // 지우기 전 전체 점검: 지울 파일(짝 영상 포함)이 모두 "색인한 그 파일 그대로"인지 먼저 본다. 하나라도 아니면 아무것도 지우지 않는다.
    let mut probe: Vec<(String, i64, Option<i64>)> = Vec::new();
    for it in &its {
        probe.push((it.file.clone(), it.size, it.mtime_ns));
        if let Some((_, vp, vs)) = &it.pair {
            probe.push((vp.clone(), *vs, it.pair_mtime_ns));
        }
    }
    match ctx.st.dsm.verify_files(&creds, &s.account, &probe).await {
        Ok(v) if v.iter().all(|x| *x != Ident::Changed) => {}
        Ok(_) => return Err(ApiError::new(409, "files changed")),
        Err(DsmError::SessionExpired) => return Err(ApiError::new(401, "authentication required")),
        Err(DsmError::PermissionDenied) => return Err(ApiError::new(403, "no permission to delete")),
        Err(e) => {
            tracing::warn!("delete preflight failed ({e})");
            return Err(ApiError::new(502, "cannot verify files"));
        }
    }
    // 하나씩 지우고, 하나라도 거절·실패하면 거기서 멈춘다 (남은 것은 건드리지 않는다). 이미 지운 것은 되돌릴 수 없으니 몇 장 지웠는지 그대로 알린다.
    let (mut gone, mut stop): (Vec<Uuid>, Option<&str>) = (Vec::new(), None);
    for it in &its {
        tracing::info!("delete file by {}: {}", s.account, it.file);
        match ctx.st.dsm.delete_file(&creds, &s.account, &it.file, it.size).await {
            Ok(()) => {
                gone.push(it.id);
                if let Some((vid, vp, vs)) = &it.pair {
                    match ctx.st.dsm.delete_file(&creds, &s.account, vp, *vs).await {
                        Ok(()) => gone.push(*vid),
                        Err(e) => tracing::warn!("delete pair video failed ({e})"),
                    }
                }
            }
            Err(DsmError::SessionExpired) => {
                stop = Some("session");
                break;
            }
            Err(DsmError::PermissionDenied) => {
                stop = Some("denied");
                break;
            }
            Err(e) => {
                tracing::warn!("delete failed ({e})");
                stop = Some(if e.to_string().contains("file changed") { "changed" } else { "failed" });
                break;
            }
        }
    }
    if !gone.is_empty() {
        let conn = ctx.db().await?;
        conn.exec("UPDATE assets SET status = 'missing', updated_at = now() WHERE id = ANY(%s::uuid[])", crate::args![gone.clone()]).await?;
        super::folders::reset_cache();
        super::albums::reset_cache();
    }
    let n = gone.iter().filter(|g| its.iter().any(|i| i.id == **g)).count();
    tracing::info!("delete by {}: {n}/{} deleted, stop={stop:?}", s.account, ids.len());
    Ok(json_with(&json!({"deleted": n, "requested": ids.len(), "skipped": ids.len() - n, "stopped": stop}), &NO_STORE))
}

#[cfg(test)]
mod tests {
    use super::{make_ticket, rel_ok, use_ticket, verify_ticket};
    use uuid::Uuid;

    #[test]
    fn ticket_binds_user_set_and_time() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let t = make_ticket("secret", 7, &[a, b], 1000, "n1");
        assert!(verify_ticket("secret", 7, &[b, a], &t, 1050).is_ok(), "순서가 달라도 같은 묶음");
        assert_eq!(verify_ticket("secret", 7, &[a], &t, 1050), Err("confirmation required"), "다른 사진 묶음");
        assert_eq!(super::verify_ticket_for("convert-apple", "secret", 7, &[a, b], &t, 1050), Err("confirmation required"), "다른 동작");
        assert_eq!(verify_ticket("secret", 7, &[a, b, Uuid::from_u128(3)], &t, 1050), Err("confirmation required"), "사진이 더 들어감");
        assert_eq!(verify_ticket("secret", 8, &[a, b], &t, 1050), Err("confirmation required"), "다른 사용자");
        assert_eq!(verify_ticket("other", 7, &[a, b], &t, 1050), Err("confirmation required"), "다른 비밀값");
        assert_eq!(verify_ticket("secret", 7, &[a, b], &t, 1000 + super::TICKET_TTL_SECS + 1), Err("confirmation expired"));
        assert_eq!(verify_ticket("secret", 7, &[a, b], "", 1050), Err("confirmation required"));
        assert_eq!(verify_ticket("secret", 7, &[a, b], "9999999999.n1.00", 1050), Err("confirmation required"));
        assert_eq!(verify_ticket("secret", 7, &[a, b], "9999999999.00", 1050), Err("confirmation required"), "자리가 모자란 모양");
        // 만료 시각을 늘려 고쳐 쓰면 서명이 맞지 않는다
        let forged = format!("{}.{}", 9_999_999_999i64, t.splitn(2, '.').nth(1).unwrap());
        assert_eq!(verify_ticket("secret", 7, &[a, b], &forged, 1050), Err("confirmation required"));
    }

    #[test]
    fn same_ids_same_second_get_different_tickets() {
        let a = Uuid::from_u128(1);
        let (t1, t2) = (make_ticket("s", 1, &[a], 500, "n1"), make_ticket("s", 1, &[a], 500, "n2"));
        assert_ne!(t1, t2);
        assert!(verify_ticket("s", 1, &[a], &t1, 501).is_ok() && verify_ticket("s", 1, &[a], &t2, 501).is_ok());
    }

    #[test]
    fn ticket_is_single_use() {
        assert!(use_ticket("t-unit-1", 2_000_000_000, 1));
        assert!(!use_ticket("t-unit-1", 2_000_000_000, 2), "두 번째는 거절");
        assert!(use_ticket("t-unit-2", 2_000_000_000, 3));
    }

    #[test]
    fn only_plain_file_paths() {
        assert!(rel_ok("mina/Uploads/2026-11/c.jpg", "c.jpg"));
        assert!(rel_ok("gen/2019/IMG_1 (1).HEIC", "IMG_1 (1).HEIC"));
        assert!(!rel_ok("", "c.jpg"));
        assert!(!rel_ok("/mina/c.jpg", "c.jpg"));
        assert!(!rel_ok("mina/../bob/c.jpg", "c.jpg"));
        assert!(!rel_ok("mina//c.jpg", "c.jpg"));
        assert!(!rel_ok("mina/./c.jpg", "c.jpg"));
        assert!(!rel_ok("mina/c.jpg/", "c.jpg"));
        assert!(!rel_ok("mina/*.jpg", "*.jpg"));
        assert!(!rel_ok("mina/c.jpg", "d.jpg")); // 파일 이름 칸과 다르면 거절
        assert!(!rel_ok("mina/Uploads", "Uploads")); // 확장자 없는 것(폴더 모양)은 거절
        assert!(!rel_ok("mina/.hidden.jpg", ".hidden.jpg"));
    }
}
