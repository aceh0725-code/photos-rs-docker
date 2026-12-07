//! 0.85.0: 올라가 있는 사진의 모션 포토 <-> 라이브 포토 변환 ("라이브 포토 변환"). 원본은 변환본으로 바꾼다.
//! - 대상 apple: 모션 포토(한 파일) -> 사진 + MOV (아이폰·Synology Photos). 대상 android: 라이브 포토(사진 + MOV) -> 모션 포토 한 파일.
//! - 확인(check): 바꿀 수 있는 사진, 쓰기 권한, 새 이름이 비어 있는지 본다. 바꿀 수 있는 사진만의 확인표를 준다.
//! - 변환: ① 모두 변환해 임시 이름(.converting.tmp, 색인하지 않음)으로 올리고 크기를 확인한다. 하나라도 안 되면 임시 파일만 치우고 원본은 그대로.
//!   ② 원본이 색인한 그대로인지 한 번 더 본다. ③ 한 장씩 원본 삭제(휴지통 규칙은 삭제와 같음) -> 임시 파일 이름을 원래 이름으로.
//!   사진의 경로가 그대로라 색인의 사진 번호가 유지되고 즐겨찾기·태그·앨범이 그대로다.
use std::io::Write;

use axum::routing::post;
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::delete::{ids_of, items_why, make_ticket_for, rights, use_ticket, verify_ticket_for, Claim, Item};
use crate::db::RowExt;
use crate::dsm::{DsmCredentials, DsmError, Ident};
use crate::livemotion;
use crate::sessions::AppSession;
use crate::web::*;

/// 한 번에 바꾸는 장수 (한 장에 몇 초 걸린다)
/// 0.85.4: 20 → 20000 (사용자 요청으로 장수 상한을 풀었다. 요청 본문 2MB 안에 들어가는 크기)
const MAX_ITEMS: usize = 20000;
const TMP: &str = ".converting.tmp";
const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "no-store")];

pub fn routes() -> Router {
    Router::new().route("/api/assets/live/check", post(check)).route("/api/assets/live", post(convert))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Apple,
    Android,
}

impl Target {
    fn parse(body: &Bytes) -> ApiResult<Target> {
        match parse_json_body(body)?.get("target").and_then(|v| v.as_str()) {
            Some("apple") => Ok(Target::Apple),
            Some("android") => Ok(Target::Android),
            _ => Err(ApiError::unprocessable("target: apple | android")),
        }
    }
    fn kind(self) -> &'static str {
        match self {
            Target::Apple => "convert-apple",
            Target::Android => "convert-android",
        }
    }
}

/// 이 사진을 그 대상으로 바꿀 수 있는가. 아니면 까닭: already(이미 그 형식) not_motion(모션·라이브 포토 아님) format(HEIC·JPEG 아님)
fn classify(t: Target, name: &str, status: Option<&str>, source: Option<&str>, has_pair: bool) -> Result<(), &'static str> {
    if status != Some("supported") {
        return Err("not_motion");
    }
    let low = name.to_lowercase();
    if ![".heic", ".heif", ".jpg", ".jpeg"].iter().any(|e| low.ends_with(e)) {
        return Err("format");
    }
    match (t, source) {
        (Target::Apple, Some("embedded_range")) => Ok(()),
        (Target::Apple, Some("sidecar_file")) | (Target::Android, Some("embedded_range")) => Err("already"),
        (Target::Android, Some("sidecar_file")) if has_pair => Ok(()),
        _ => Err("not_motion"),
    }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |x| x.0)
}

struct One {
    it: Item,
    name: String,
    key: String,
    rel: String,
}

struct Plan {
    ok: Vec<One>,
    skipped: std::collections::BTreeMap<&'static str, usize>,
    missing: usize,
    denied: usize,
}

async fn plan(ctx: &Ctx, s: &AppSession, creds: &DsmCredentials, ids: &[Uuid], t: Target) -> ApiResult<Plan> {
    let (mut its, drops) = items_why(ctx, s, ids).await?;
    // 삭제와 같은 규칙: :ro 마운트는 막지 않고 DSM 쓰기 권한이 정한다
    for i in its.iter_mut() {
        i.ro = false;
    }
    let all: Vec<Uuid> = its.iter().map(|i| i.id).collect();
    let rows = {
        let conn = ctx.db().await?;
        conn.q("SELECT id, filename, source_key, relative_path, motion_status, motion_source FROM assets WHERE id = ANY(%s::uuid[])", crate::args![all]).await?
    };
    let mut skipped = std::collections::BTreeMap::new();
    let mut ok = Vec::new();
    let mut stems = std::collections::HashSet::new();
    let limit = ctx.st.settings.live_max_mb.saturating_mul(1024 * 1024);
    for it in its {
        let Some(r) = rows.iter().find(|r| r.uuid(0) == it.id) else { continue };
        let name = r.s(1);
        let why = classify(t, &name, r.os(4).as_deref(), r.os(5).as_deref(), it.pair.is_some())
            .and_then(|_| if it.size + it.pair.as_ref().map_or(0, |p| p.2) > limit { Err("too_big") } else { Ok(()) })
            // 같은 폴더의 IMG.heic 와 IMG.jpg 는 같은 IMG.MOV 를 쓰게 된다
            .and_then(|_| if t == Target::Apple && !stems.insert(format!("{}/{}", it.folder, stem(&name).to_lowercase())) { Err("name_taken") } else { Ok(()) });
        match why {
            Ok(()) => ok.push(One { it, name, key: r.s(2), rel: r.s(3) }),
            Err(w) => *skipped.entry(w).or_default() += 1,
        }
    }
    // 새로 생기는 MOV 이름과 임시 이름이 비어 있어야 한다 (사용자가 요청한 동작이라 파일을 본다)
    let mut paths = Vec::new();
    for o in &ok {
        if t == Target::Apple {
            paths.push(format!("{}/{}.MOV", o.it.folder, stem(&o.name)));
        }
    }
    if !paths.is_empty() {
        let found = ctx.st.dsm.stat_paths(creds, &s.account, &paths).await.map_err(dsm_err)?;
        let taken: Vec<bool> = found.iter().map(|x| x.is_some()).collect();
        let mut k = 0;
        ok.retain(|_| {
            let free = !taken.get(k).copied().unwrap_or(true);
            k += 1;
            if !free {
                *skipped.entry("name_taken").or_default() += 1;
            }
            free
        });
    }
    let mut denied = 0;
    if !ok.is_empty() {
        let mine: Vec<Item> = ok.iter().map(|o| clone_item(&o.it)).collect();
        let (bad, _, _) = rights(ctx, s, &mine).await?;
        denied = ok.iter().filter(|o| bad.contains(&o.it.folder)).count();
    }
    Ok(Plan { ok, skipped, missing: drops.len(), denied })
}

fn clone_item(i: &Item) -> Item {
    Item { ro: i.ro, id: i.id, folder: i.folder.clone(), file: i.file.clone(), size: i.size, mtime_ns: i.mtime_ns, pair: i.pair.clone(), pair_mtime_ns: i.pair_mtime_ns }
}

fn dsm_err(e: DsmError) -> ApiError {
    match e {
        DsmError::SessionExpired => ApiError::new(401, "authentication required"),
        DsmError::PermissionDenied => ApiError::new(403, "no permission to write"),
        e => {
            tracing::warn!("live convert: dsm failed ({e})");
            ApiError::new(502, "cannot check files")
        }
    }
}

async fn check(ctx: Ctx, body: Bytes) -> ApiResult {
    let ids = ids_of(&body)?;
    let t = Target::parse(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    // 원본을 지우는 동작이라 삭제가 꺼져 있으면 변환도 끈다
    if !ctx.st.settings.delete_enabled {
        return Ok(json_with(&json!({"ok": false, "disabled": true, "total": ids.len(), "ids": []}), &NO_STORE));
    }
    if ids.len() > MAX_ITEMS {
        return Ok(json_with(&json!({"ok": false, "too_many": MAX_ITEMS, "total": ids.len(), "ids": []}), &NO_STORE));
    }
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    let p = plan(&ctx, &s, &creds, &ids, t).await?;
    let okids: Vec<Uuid> = p.ok.iter().map(|o| o.it.id).collect();
    let ok = !okids.is_empty() && p.denied == 0;
    let mut out = json!({"ok": ok, "total": ids.len(), "ids": okids, "skipped": p.skipped, "missing": p.missing, "denied": p.denied});
    if ok {
        out["ticket"] = json!(make_ticket_for(t.kind(), &ctx.st.settings.session_secret, s.user_id, &okids, chrono::Utc::now().timestamp(), &Uuid::new_v4().simple().to_string()));
    }
    Ok(json_with(&out, &NO_STORE))
}

/// 올려 둔 임시 파일 하나: (임시 이름 경로, 원래 이름, 크기)
#[derive(Clone)]
struct Staged {
    tmp: String,
    name: String,
    size: i64,
}

/// 원본을 읽어 바꾼다. 결과: (파일 이름, 내용, 형식)
async fn build(ctx: &Ctx, s: &AppSession, o: &One, t: Target) -> Result<Vec<(String, Vec<u8>, &'static str)>, String> {
    let src = ctx.st.settings.source(&o.key).ok_or("source")?.clone();
    // 앱이 원본을 직접 읽는 경로 (시놀로지 폴더는 컨테이너에 붙인 폴더, 앱 폴더는 실제 폴더)
    let path_of = |file: &str, rel: &str| -> Option<std::path::PathBuf> {
        if src.local {
            let k = file.rfind('/')?;
            return ctx.st.dsm.local()?.real_dir(&s.account, &file[..k]).map(|d| d.join(&file[k + 1..]));
        }
        crate::worker::full_path(&src, rel).ok()
    };
    let photo = path_of(&o.it.file, &o.rel).ok_or("path")?;
    let video = match (&o.it.pair, t) {
        (Some((_, vfile, vsize)), Target::Android) => {
            let vname = vfile.rsplit('/').next().unwrap_or("");
            let vrel = o.rel.rsplit_once('/').map_or(vname.to_string(), |x| format!("{}/{vname}", x.0));
            Some((path_of(vfile, &vrel).ok_or("path")?, *vsize))
        }
        _ => None,
    };
    let (size, name) = (o.it.size, o.name.clone());
    tokio::task::spawn_blocking(move || -> Result<Vec<(String, Vec<u8>, &'static str)>, String> {
        let read = |p: &std::path::Path, n: i64| -> Result<Vec<u8>, String> {
            let b = std::fs::read(p).map_err(|e| format!("read: {}", e.kind()))?;
            if b.len() as i64 != n {
                return Err("file changed".into());
            }
            Ok(b)
        };
        let bytes = read(&photo, size)?;
        let ctype = if bytes.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/heic" };
        match video {
            None => {
                let (still, mov, ident) = livemotion::motion_to_live(&bytes).map_err(|e| e.0)?.ok_or("not motion")?;
                // 짝이 맞는지: 식별자가 두 파일에 모두 있어야 한다
                let has = |b: &[u8]| b.windows(ident.len()).any(|w| w == ident.as_bytes());
                if !has(&still) || !has(&mov) {
                    return Err("pair check failed".into());
                }
                let mov_name = format!("{}.MOV", stem(&name));
                Ok(vec![(name, still, ctype), (mov_name, mov, "video/quicktime")])
            }
            Some((vp, vn)) => {
                let mov = read(&vp, vn)?;
                let out = livemotion::live_to_galaxy(&bytes, &mov, None, None, None).map_err(|e| e.0)?;
                // 색인기와 같은 방법으로 영상이 들어 있는 모션 포토인지 확인한다
                let mut f = tempfile::Builder::new().suffix(if ctype == "image/jpeg" { ".jpg" } else { ".heic" }).tempfile().map_err(|e| e.to_string())?;
                f.write_all(&out).map_err(|e| e.to_string())?;
                let m = crate::worker::motion::analyze(f.path(), "image", out.len() as i64);
                if m.status != Some("supported") {
                    return Err("motion check failed".into());
                }
                Ok(vec![(name, out, ctype)])
            }
        }
    })
    .await
    .map_err(|_| "join".to_string())?
}

/// 우리가 방금 올린 임시 파일만 치운다
async fn drop_staged(ctx: &Ctx, s: &AppSession, c: &DsmCredentials, files: &[Staged]) {
    for f in files {
        if let Err(e) = ctx.st.dsm.delete_file(c, &s.account, &f.tmp, f.size).await {
            tracing::warn!("live convert: could not remove temporary file {} ({e})", f.tmp);
        }
    }
}

/// 0.85.4: 장수가 많으면 오래 걸려 앱·프록시가 먼저 끊을 수 있다. 끊겨도 원본을 지우고 이름을 바꾸는 중간에 멈추지 않게 따로 돌린다.
async fn convert(ctx: Ctx, body: Bytes) -> ApiResult {
    tokio::spawn(convert_run(ctx, body)).await.map_err(|_| ApiError::new(500, "internal error"))?
}

async fn convert_run(ctx: Ctx, body: Bytes) -> ApiResult {
    ctx.check_origin()?;
    ctx.check_csrf()?;
    let ids = ids_of(&body)?;
    let t = Target::parse(&body)?;
    let s = {
        let conn = ctx.db().await?;
        ctx.require_session(&conn).await?
    };
    if !ctx.st.settings.delete_enabled {
        return Err(ApiError::new(403, "deletion disabled"));
    }
    if ids.len() > MAX_ITEMS {
        return Err(ApiError::new(413, "too many"));
    }
    let Some(creds) = ctx.st.sessions.credentials(&s) else { return Err(ApiError::new(401, "authentication required")) };
    let ticket = parse_json_body(&body).ok().and_then(|b| b.get("ticket").and_then(|t| t.as_str()).map(|t| t.to_string())).unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let exp = verify_ticket_for(t.kind(), &ctx.st.settings.session_secret, s.user_id, &ids, &ticket, now).map_err(|e| ApiError::new(403, e))?;
    if !use_ticket(&ticket, exp, now) {
        return Err(ApiError::new(403, "confirmation required"));
    }
    let Some(_claim) = Claim::take(&ids) else { return Err(ApiError::new(409, "busy")) };
    let p = plan(&ctx, &s, &creds, &ids, t).await?;
    if p.denied > 0 {
        return Err(ApiError::new(403, "no permission to write"));
    }
    if p.ok.len() != ids.len() {
        return Err(ApiError::new(409, "some photos cannot be converted"));
    }
    let spool = Some(std::path::PathBuf::from(&ctx.st.settings.upload_tmp)).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);

    // ① 모두 만들어 임시 이름으로 올린다
    let mut staged: Vec<Vec<Staged>> = Vec::new();
    // 0.85.3: 라이브 포토로 바꾼 사진의 크기·촬영 시각 (바꾸기가 끝난 사진만 live_origins 에 적는다)
    let mut conv: Vec<Option<(i64, Option<chrono::DateTime<chrono::Utc>>)>> = Vec::new();
    let mut fail: Option<(String, String)> = None;
    'all: for o in &p.ok {
        let outs = match build(&ctx, &s, o, t).await {
            Ok(v) => v,
            Err(e) => {
                fail = Some((o.name.clone(), e));
                break;
            }
        };
        staged.push(Vec::new());
        conv.push(match (t, outs.first()) {
            (Target::Apple, Some((_, still, _))) => {
                let (b, tz) = (still.clone(), ctx.st.settings.tz());
                let ctime = tokio::task::spawn_blocking(move || crate::api::upload::still_capture_time(&b, &tz)).await.ok().flatten();
                Some((still.len() as i64, ctime))
            }
            _ => None,
        });
        // 원본의 수정 시각을 그대로 둔다 (촬영 시각이 없는 사진의 날짜가 바뀌지 않게)
        let mtime = o.it.mtime_ns.map(|ns| ns / 1_000_000);
        for (name, bytes, ctype) in outs {
            let tmp_name = format!("{name}{TMP}");
            let path = format!("{}/{tmp_name}", o.it.folder);
            let size = bytes.len() as i64;
            let up = async {
                let mut f = tempfile::NamedTempFile::new_in(&spool).map_err(|e| e.to_string())?;
                f.write_all(&bytes).and_then(|_| f.flush()).map_err(|e| e.to_string())?;
                match ctx.st.dsm.upload(&creds, &s.account, &o.it.folder, &tmp_name, f.path(), size as u64, ctype, mtime).await {
                    Ok(true) => Ok(()),
                    Ok(false) => Err("temporary name already exists".to_string()),
                    Err(e) => Err(e.to_string()),
                }
            };
            if let Err(e) = up.await {
                fail = Some((o.name.clone(), e));
                break 'all;
            }
            staged.last_mut().expect("pushed").push(Staged { tmp: path.clone(), name, size });
            let there = ctx.st.dsm.stat_paths(&creds, &s.account, &[path]).await.ok().and_then(|v| v.first().cloned().flatten()).map(|x| x.1);
            if there != Some(size) {
                fail = Some((o.name.clone(), "uploaded size differs".into()));
                break 'all;
            }
        }
    }
    // ② 원본이 색인한 그대로인지
    if fail.is_none() {
        let mut probe: Vec<(String, i64, Option<i64>)> = Vec::new();
        for o in &p.ok {
            probe.push((o.it.file.clone(), o.it.size, o.it.mtime_ns));
            if let Some((_, vp, vs)) = &o.it.pair {
                probe.push((vp.clone(), *vs, o.it.pair_mtime_ns));
            }
        }
        match ctx.st.dsm.verify_files(&creds, &s.account, &probe).await {
            Ok(v) if v.iter().all(|x| *x == Ident::Same) => {}
            Ok(_) => fail = Some((String::new(), "files changed".into())),
            Err(e) => fail = Some((String::new(), e.to_string())),
        }
    }
    if let Some((name, why)) = fail {
        tracing::warn!("live convert by {}: nothing replaced ({name}: {why})", s.account);
        drop_staged(&ctx, &s, &creds, &staged.concat()).await;
        return Ok(json_with(&json!({"converted": 0, "requested": ids.len(), "stopped": "prepare", "name": name}), &NO_STORE));
    }

    // ③ 한 장씩 원본을 지우고 임시 파일 이름을 원래 이름으로
    let mut done: Vec<&One> = Vec::new();
    let mut stop: Option<&str> = None;
    let mut left: Option<String> = None;
    for (k, o) in p.ok.iter().enumerate() {
        tracing::info!("live convert by {}: replace {}", s.account, o.it.file);
        if let Err(e) = ctx.st.dsm.delete_file(&creds, &s.account, &o.it.file, o.it.size).await {
            tracing::warn!("live convert: could not remove original ({e})");
            drop_staged(&ctx, &s, &creds, &staged[k..].concat()).await;
            stop = Some("delete");
            break;
        }
        if let (Target::Android, Some((_, vp, vs))) = (t, &o.it.pair) {
            if let Err(e) = ctx.st.dsm.delete_file(&creds, &s.account, vp, *vs).await {
                // 사진은 아래에서 바꾼다. 남은 MOV 는 따로 보일 뿐이다
                tracing::warn!("live convert: could not remove paired video ({e})");
            }
        }
        for f in &staged[k] {
            if let Err(e) = ctx.st.dsm.rename_path(&creds, &s.account, &f.tmp, &f.name).await {
                tracing::warn!("live convert: rename failed, converted file stays as {} ({e})", f.tmp);
                stop = Some("rename");
                left = Some(f.tmp.rsplit('/').next().unwrap_or("").to_string());
            }
        }
        if stop.is_some() {
            // 이 사진 뒤의 것은 원본을 그대로 두고 임시 파일만 치운다
            drop_staged(&ctx, &s, &creds, &staged[k + 1..].concat()).await;
            break;
        }
        done.push(o);
        if let Some(Some((conv_size, ctime))) = conv.get(k) {
            crate::api::upload::record_live_origin(&ctx.st, &o.name, o.it.size, *conv_size, *ctime).await;
        }
    }
    // 바뀐 파일을 다시 색인한다. 경로가 같아 사진 번호(즐겨찾기·태그·앨범)는 그대로다
    if !done.is_empty() || stop == Some("rename") {
        let conn = ctx.db().await?;
        for o in &p.ok {
            conn.exec("UPDATE assets SET mtime_ns = 0, updated_at = now() WHERE id = %s", crate::args![o.it.id]).await?;
        }
        if t == Target::Android {
            let gone: Vec<Uuid> = done.iter().filter_map(|o| o.it.pair.as_ref().map(|x| x.0)).collect();
            conn.exec("UPDATE assets SET status = 'missing', updated_at = now() WHERE id = ANY(%s::uuid[])", crate::args![gone]).await?;
        }
        for o in &p.ok {
            let mut rels = vec![o.rel.clone()];
            if t == Target::Apple {
                let n = format!("{}.MOV", stem(&o.name));
                rels.push(o.rel.rsplit_once('/').map_or(n.clone(), |x| format!("{}/{n}", x.0)));
            }
            for rel in rels {
                let _ = crate::jobs::enqueue_simple(&conn, "sync_path", &format!("sync_path:{}:{rel}", o.key), json!({"source_key": o.key, "relative_path": rel})).await;
            }
        }
        super::folders::reset_cache();
        super::albums::reset_cache();
    }
    tracing::info!("live convert by {}: {}/{} replaced, stop={stop:?}", s.account, done.len(), ids.len());
    let out: J = json!({"converted": done.len(), "requested": ids.len(), "stopped": stop, "left": left});
    Ok(json_with(&out, &NO_STORE))
}

#[cfg(test)]
mod tests {
    use super::{classify, Target};

    #[test]
    fn who_can_convert() {
        let (a, g) = (Target::Apple, Target::Android);
        let (ok, emb, side) = (Some("supported"), Some("embedded_range"), Some("sidecar_file"));
        assert_eq!(classify(a, "a.heic", ok, emb, false), Ok(()));
        assert_eq!(classify(a, "a.JPG", ok, emb, false), Ok(()));
        assert_eq!(classify(a, "a.heic", ok, side, true), Err("already"));
        assert_eq!(classify(g, "a.HEIC", ok, side, true), Ok(()));
        assert_eq!(classify(g, "a.heic", ok, side, false), Err("not_motion"), "짝 영상이 없으면");
        assert_eq!(classify(g, "a.jpg", ok, emb, false), Err("already"));
        assert_eq!(classify(a, "a.heic", None, None, false), Err("not_motion"));
        assert_eq!(classify(a, "a.avif", ok, emb, false), Err("format"));
    }
}
