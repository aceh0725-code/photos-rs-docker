//! 0.82.0: 여러 장 선택의 "폴더로 옮기기".
//! - 확인(check): 고른 사진이 들어 있는 폴더의 쓰기 권한(삭제와 같은 판정, 읽기 전용(:ro) 연결은 막음), 옮길 폴더의 쓰기 권한,
//!   옮길 폴더에 같은 이름이 있는지 본다. 하나라도 안 되면 ok=false 이고 아무것도 옮기지 않는다.
//! - 옮기기: 같은 쪽(시놀로지끼리 / 앱 폴더끼리)은 그대로 옮기고(DSM CopyMove, 직접 rename),
//!   시놀로지 ↔ 앱 폴더는 복사 → 크기 확인 → 원본 지우기(삭제와 같은 방식: DSM 휴지통 / 내 폴더 #recycle) 순서로 한 장씩 한다.
//!   라이브 포토의 짝 MOV 도 함께 옮긴다. 중간에 하나라도 안 되면 거기서 멈추고 몇 장 옮겼는지 알린다.
//! - 옮긴 사진은 DB 의 경로를 바로 새 자리로 고친다(사진 id 가 그대로라 즐겨찾기·앨범·태그가 유지된다).
use std::collections::{HashMap, HashSet};

use axum::routing::post;
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::delete::{ids_of, items, rights, Claim, Item};
use crate::db::RowExt;
use crate::dsm::DsmError;
use crate::sessions::AppSession;
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "no-store")];

pub fn routes() -> Router {
    Router::new().route("/api/assets/move/check", post(check)).route("/api/assets/move", post(do_move))
}

/// 파일 하나(사진 또는 짝 MOV)
#[derive(Clone)]
struct One {
    id: Uuid,
    key: String,
    rel: String,
    name: String,
    file: String,
    size: i64,
    mime: String,
    mtime_ms: Option<i64>,
}

struct Plan {
    its: Vec<Item>,
    /// 사진마다 [사진, (짝 MOV)]
    groups: Vec<Vec<One>>,
    dest: super::folder_ops::Target,
    bad: HashSet<String>,
    unknown: usize,
    same: usize,
    conflicts: Vec<String>,
    dest_write: Option<bool>,
}

fn folder_of(body: &Bytes) -> ApiResult<i64> {
    parse_json_body(body)?.get("folder_id").and_then(|v| v.as_i64()).ok_or_else(|| ApiError::unprocessable("folder_id: field required"))
}

async fn plan(ctx: &Ctx, s: &AppSession, ids: &[Uuid], dest_id: i64) -> ApiResult<Plan> {
    let Some(creds) = ctx.st.sessions.credentials(s) else { return Err(ApiError::new(401, "authentication required")) };
    let dest = super::folder_ops::target(ctx, s, dest_id).await?;
    let its = items(ctx, s, ids).await?;
    let unknown = ids.len() - its.len();
    let mut all: Vec<Uuid> = its.iter().map(|i| i.id).collect();
    all.extend(its.iter().filter_map(|i| i.pair.as_ref().map(|p| p.0)));
    let conn = ctx.db().await?;
    let rows = conn.q("SELECT id, source_key, relative_path, filename, mime_type, mtime_ns FROM assets WHERE id = ANY(%s::uuid[])", crate::args![all]).await?;
    let by: HashMap<Uuid, &tokio_postgres::Row> = rows.iter().map(|r| (r.uuid(0), r)).collect();
    let one = |id: Uuid, file: &str, size: i64| -> Option<One> {
        let r = by.get(&id)?;
        Some(One {
            id,
            key: r.s(1),
            rel: r.s(2),
            name: r.s(3),
            file: file.to_string(),
            size,
            mime: r.os(4).unwrap_or_default(),
            mtime_ms: r.oi64(5).map(|ns| ns / 1_000_000),
        })
    };
    let mut groups = Vec::new();
    for it in &its {
        let Some(a) = one(it.id, &it.file, it.size) else { continue };
        let mut g = vec![a];
        if let Some((vid, vp, vs)) = &it.pair {
            if let Some(v) = one(*vid, vp, *vs) {
                g.push(v);
            }
        }
        groups.push(g);
    }
    let same = its.iter().filter(|i| i.folder == dest.dsm_path).count();
    // 옮길 폴더에 같은 이름: 고른 것끼리 겹치는 이름, 그 폴더에 이미 있는 파일(디스크를 직접 본다: 사용자가 요청한 동작)
    let mut names: Vec<String> = groups.iter().flatten().map(|o| o.name.clone()).collect();
    let mut seen = HashSet::new();
    let mut conflicts: Vec<String> = names.iter().filter(|n| !seen.insert(n.to_lowercase())).cloned().collect();
    names.sort();
    names.dedup();
    let targets: Vec<String> = names.iter().map(|n| format!("{}/{n}", dest.dsm_path)).collect();
    if same == 0 && !targets.is_empty() {
        match ctx.st.dsm.stat_paths(&creds, &s.account, &targets).await {
            Ok(st) => conflicts.extend(names.iter().zip(st).filter(|(_, x)| x.is_some()).map(|(n, _)| n.clone())),
            Err(DsmError::SessionExpired) => return Err(ApiError::new(401, "dsm session ended")),
            Err(e) => {
                tracing::warn!("move check: could not look at destination ({e})");
                return Err(ApiError::new(502, "could not check destination"));
            }
        }
    }
    let (bad, _, _) = rights(ctx, s, &its).await?;
    let (dest_write, _) = ctx.st.dsm.write_info(&creds, &s.account, &dest.dsm_path).await;
    Ok(Plan { its, groups, dest, bad, unknown, same, conflicts, dest_write })
}

impl Plan {
    fn denied(&self) -> usize {
        self.its.iter().filter(|i| self.bad.contains(&i.folder) && !i.ro).count()
    }
    fn ro(&self) -> usize {
        self.its.iter().filter(|i| i.ro).count()
    }
    fn ok(&self) -> bool {
        !self.its.is_empty() && self.unknown == 0 && self.denied() == 0 && self.ro() == 0 && self.same == 0 && self.conflicts.is_empty() && self.dest_write != Some(false)
    }
    fn json(&self, total: usize) -> J {
        json!({
            "ok": self.ok(), "total": total, "unknown": self.unknown, "denied": self.denied(), "read_only_mount": self.ro(),
            "same_folder": self.same, "conflicts": self.conflicts.iter().take(5).collect::<Vec<_>>(), "conflict_count": self.conflicts.len(),
            "dest_denied": self.dest_write == Some(false),
        })
    }
}

async fn check(ctx: Ctx, body: Bytes) -> ApiResult {
    let ids = ids_of(&body)?;
    let fid = folder_of(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let p = plan(&ctx, &s, &ids, fid).await?;
    Ok(json_with(&p.json(ids.len()), &NO_STORE))
}

/// 앱이 그 파일을 직접 읽을 수 있는 경로 (시놀로지 폴더는 컨테이너에 붙인 폴더, 앱 폴더는 실제 폴더)
fn local_path(ctx: &Ctx, account: &str, o: &One) -> Option<std::path::PathBuf> {
    let src = ctx.st.settings.source(&o.key)?;
    if src.local {
        let k = o.file.rfind('/')?;
        return ctx.st.dsm.local()?.real_dir(account, &o.file[..k]).map(|d| d.join(&o.file[k + 1..]));
    }
    crate::worker::full_path(src, &o.rel).ok()
}

/// 옮긴 파일의 DB 경로를 새 자리로 (사진 id 가 그대로라 즐겨찾기·앨범·태그가 유지된다).
async fn relocate(conn: &mut crate::db::Db, ctx: &Ctx, moved: &[One], dest: &super::folder_ops::Target) -> anyhow::Result<usize> {
    let Some(src) = ctx.st.settings.source(&dest.key) else { return Ok(0) };
    let folder = crate::worker::sync::ensure_folder(conn, &dest.key, &dest.rel).await?;
    let mut n = 0;
    for o in moved {
        let rel = if dest.rel.is_empty() { o.name.clone() } else { format!("{}/{}", dest.rel, o.name) };
        // 새 경로에 지워진 사진의 기록만 있으면 비켜 두고, 살아 있는 기록이 있으면(색인이 먼저 본 경우) 색인에 맡긴다
        super::folder_ops::set_aside_stale(conn, &dest.key, &rel, false).await?;
        if conn.q1("SELECT 1 FROM assets WHERE source_key = %s AND relative_path = %s", crate::args![dest.key.clone(), rel.clone()]).await?.is_some() {
            continue;
        }
        conn.exec(
            "UPDATE assets SET source_key = %s, source_type = %s, relative_path = %s, folder_id = %s, updated_at = now() WHERE id = %s",
            crate::args![dest.key.clone(), src.type_.clone(), rel, folder, o.id],
        )
        .await?;
        n += 1;
    }
    Ok(n)
}

async fn do_move(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let ids = ids_of(&body)?;
    let fid = folder_of(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    let Some(_claim) = Claim::take(&ids) else { return Err(ApiError::new(409, "busy")) };
    let p = plan(&ctx, &s, &ids, fid).await?;
    if !p.ok() {
        let code = if p.denied() > 0 || p.ro() > 0 || p.dest_write == Some(false) { 403 } else { 409 };
        return Err(ApiError::new(code, "cannot move"));
    }
    let dest_lib = p.dest.dsm_path.starts_with(crate::config::LIB_PREFIX);
    let (same, cross): (Vec<&Vec<One>>, Vec<&Vec<One>>) = p.groups.iter().partition(|g| g[0].file.starts_with(crate::config::LIB_PREFIX) == dest_lib);
    let mut moved: Vec<One> = Vec::new();
    let mut stop: Option<&str> = None;
    // 1) 같은 쪽: 한 번에 옮기고, 끝난 뒤 한 장씩 확인한다 (새 자리에 같은 크기로 있고 원래 자리에 없으면 옮겨진 것)
    if !same.is_empty() {
        let files: Vec<One> = same.iter().flat_map(|g| g.iter().cloned()).collect();
        let paths: Vec<String> = files.iter().map(|o| o.file.clone()).collect();
        let r = ctx.st.dsm.move_files(&creds, &s.account, &paths, &p.dest.dsm_path).await;
        match &r {
            Err(DsmError::SessionExpired) => stop = Some("session"),
            Err(DsmError::PermissionDenied) => stop = Some("denied"),
            Err(e) => {
                tracing::warn!("move failed ({e})");
                stop = Some("failed");
            }
            Ok(()) => {}
        }
        let news: Vec<String> = files.iter().map(|o| format!("{}/{}", p.dest.dsm_path, o.name)).collect();
        let a = ctx.st.dsm.stat_paths(&creds, &s.account, &news).await.unwrap_or_default();
        let b = ctx.st.dsm.stat_paths(&creds, &s.account, &paths).await.unwrap_or_default();
        for (i, o) in files.iter().enumerate() {
            if a.get(i).cloned().flatten().map(|x| x.1) == Some(o.size) && b.get(i).map(|x| x.is_none()).unwrap_or(false) {
                moved.push(o.clone());
            }
        }
        if r.is_ok() && moved.len() < files.len() {
            stop = Some("failed");
        }
    }
    // 2) 시놀로지 ↔ 앱 폴더: 한 장씩 복사 → 크기 확인 → 원본 지우기
    if stop.is_none() {
        'outer: for g in &cross {
            for o in g.iter() {
                let Some(lp) = local_path(&ctx, &s.account, o) else {
                    stop = Some("failed");
                    break 'outer;
                };
                match ctx.st.dsm.upload(&creds, &s.account, &p.dest.dsm_path, &o.name, &lp, o.size as u64, &o.mime, o.mtime_ms).await {
                    Ok(true) => {}
                    Ok(false) => {
                        stop = Some("exists");
                        break 'outer;
                    }
                    Err(DsmError::SessionExpired) => {
                        stop = Some("session");
                        break 'outer;
                    }
                    Err(DsmError::PermissionDenied) => {
                        stop = Some("denied");
                        break 'outer;
                    }
                    Err(e) => {
                        tracing::warn!("move copy failed ({e})");
                        stop = Some("failed");
                        break 'outer;
                    }
                }
                let to = format!("{}/{}", p.dest.dsm_path, o.name);
                let ok = ctx.st.dsm.stat_paths(&creds, &s.account, &[to]).await.ok().and_then(|v| v.first().cloned().flatten()).map(|x| x.1) == Some(o.size);
                if !ok {
                    // 복사본이 원본과 다르다: 원본은 그대로 둔다
                    tracing::warn!("move copy size mismatch: {}", o.name);
                    stop = Some("failed");
                    break 'outer;
                }
                match ctx.st.dsm.delete_file(&creds, &s.account, &o.file, o.size).await {
                    Ok(()) => moved.push(o.clone()),
                    Err(e) => {
                        // 복사본은 새 자리에 있고 원본도 남았다 (둘 다 보인다). 지우지 못한 이유를 알린다
                        tracing::warn!("move: copied but could not remove the original ({e})");
                        stop = Some("copied");
                        break 'outer;
                    }
                }
            }
        }
    }
    let mut conn = ctx.db().await?;
    let fixed = if moved.is_empty() { 0 } else { relocate(&mut conn, &ctx, &moved, &p.dest).await.map_err(|_| ApiError::new(500, "internal error"))? };
    // 옮긴 자리와 원래 자리를 다시 훑게 한다 (DB 를 못 고친 것도 여기서 맞춰진다)
    let mut dirs: HashSet<(String, String)> = moved.iter().map(|o| (o.key.clone(), o.rel.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default())).collect();
    dirs.insert((p.dest.key.clone(), p.dest.rel.clone()));
    for (k, rel) in dirs {
        let _ = crate::jobs::enqueue(
            &conn,
            "sync_dir",
            &format!("sync_dir:{k}:{rel}"),
            json!({"source_key": k, "relative_path": rel}),
            crate::jobs::Enq { priority: crate::worker::sync::SCAN_JOB_PRIORITY, ..Default::default() },
        )
        .await;
    }
    super::folders::reset_cache();
    super::albums::reset_cache();
    let n = moved.iter().filter(|o| ids.contains(&o.id)).count();
    tracing::info!("move by {}: {n}/{} moved to {}:{} (db {fixed}), stop={stop:?}", s.account, ids.len(), p.dest.key, p.dest.rel);
    Ok(json_with(&json!({"moved": n, "requested": ids.len(), "skipped": ids.len() - n, "stopped": stop}), &NO_STORE))
}
