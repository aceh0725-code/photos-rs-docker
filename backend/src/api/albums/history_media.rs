//! 활동 기록과 앨범 경로의 미디어.
//! albums.rs 에서 옮겨 왔을 뿐 내용은 같다.
use super::*;

// ---------------------------------------------------------------- 활동 기록

pub(super) fn role_ko(r: Option<&str>) -> &'static str {
    match r {
        Some("owner") => "소유자",
        Some("editor") => "편집자",
        Some("viewer") => "보기만 하는 멤버",
        _ => "",
    }
}

pub(super) fn py_str(v: &J) -> String {
    match v {
        J::String(s) => s.clone(),
        J::Null => "None".into(),
        J::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    }
}

pub(super) fn target_of(d: &Map<String, J>) -> Option<i64> {
    let t = d.get("target")?;
    let s = py_str(t);
    let digits = s.trim_start_matches('-');
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

pub(super) fn audit_text(action: &str, d: &Map<String, J>, who: Option<&str>) -> String {
    let n = d.get("count").filter(|v| !v.is_null() && *v != &J::from(0) && *v != &J::Bool(false)).map(py_str);
    let role = role_ko(d.get("role").and_then(|v| v.as_str()));
    let who = who.unwrap_or("멤버");
    match action {
        "album.create" => "앨범을 만들었어요".into(),
        "album.update" => "앨범 이름을 바꿨어요".into(),
        "album.delete" => "앨범을 삭제했어요".into(),
        "items.add" => n.map(|n| format!("사진 {n}개를 앨범에 넣었어요")).unwrap_or_else(|| "사진을 앨범에 넣었어요".into()),
        "items.remove" => n.map(|n| format!("사진 {n}개를 앨범에서 뺐어요 (원본은 그대로)")).unwrap_or_else(|| "사진을 앨범에서 뺐어요 (원본은 그대로)".into()),
        "member.invite" => format!(
            "{}님을 {}로 초대했어요",
            d.get("account").map(py_str).unwrap_or_else(|| "다른 사람".into()),
            if role.is_empty() { "멤버" } else { role }
        ),
        "member.invite_revoke" => "보낸 초대를 취소했어요".into(),
        "member.accept" => "초대를 수락해 앨범에 참여했어요".into(),
        "member.decline" => "초대를 거절했어요".into(),
        "member.role" => {
            if role.is_empty() {
                format!("{who}님의 권한을 바꿨어요")
            } else {
                format!("{who}님의 권한을 {role}(으)로 바꿨어요")
            }
        }
        "member.remove" => format!("{who}님을 앨범에서 내보냈어요"),
        "member.leave" => "앨범에서 나갔어요".into(),
        "scope.create" => "폴더 조건을 추가했어요 (승인 전에는 아무에게도 보이지 않아요)".into(),
        "scope.approve" => {
            let t = d.get("total").filter(|v| !v.is_null()).map(|v| format!(" (사진 {}개)", py_str(v))).unwrap_or_default();
            format!("폴더 조건을 승인했어요{t}")
        }
        "scope.revoke" => "폴더 조건을 철회했어요. 그 조건으로 들어온 사진은 바로 보이지 않아요".into(),
        _ => "앨범을 수정했어요".into(),
    }
}

pub(super) async fn audit(Path(aid): Path<String>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    need(&conn, aid, s.user_id, &["owner"]).await?;
    let rows = conn
        .q(
            "SELECT l.id, l.action, l.detail, l.created_at, u.dsm_account FROM album_audit_logs l LEFT JOIN users u ON u.id = l.actor_id \
             WHERE l.album_id = %s ORDER BY l.id DESC LIMIT 100",
            crate::args![aid],
        )
        .await?;
    let details: Vec<J> = rows.iter().map(|r| r.v(2).to_json()).collect();
    let tids: Vec<i64> = details
        .iter()
        .filter_map(|d| d.as_object().and_then(target_of))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut names: HashMap<i64, String> = HashMap::new();
    if !tids.is_empty() {
        for r in conn.q("SELECT id, dsm_account FROM users WHERE id = ANY(%s)", crate::args![tids]).await? {
            names.insert(r.i64(0), r.s(1));
        }
    }
    let empty = Map::new();
    let out: Vec<J> = rows
        .iter()
        .zip(details.iter())
        .map(|(r, d)| {
            let dm = d.as_object().unwrap_or(&empty);
            let who = target_of(dm).and_then(|t| names.get(&t).cloned());
            json!({"id": r.i64(0), "action": r.s(1), "text": audit_text(&r.s(1), dm, who.as_deref()), "detail": J::Object(dm.clone()),
                   "at": iso_z(&r.ts(3)), "actor": r.v(4).to_json()})
        })
        .collect();
    ok(json!({"log": out}))
}

// ---------------------------------------------------------------- 앨범 경로의 미디어

pub(super) struct Gate {
    pub(super) kind: String,
    pub(super) motion_ok: bool,
    pub(super) gps_ok: bool,
    pub(super) role: String,
}

pub(super) async fn gate(ctx: &Ctx, aid: i64, asset_id: &str) -> ApiResult<Gate> {
    let Some(id) = parse_uuid_lenient(asset_id) else { return Err(nf()) };
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let role = need(&conn, aid, s.user_id, &[]).await?;
    let mut p = params(&ctx.st, &s, aid, &role);
    p.push(("asset", id.into()));
    let Some(r) = conn.qn1(&gate_sql(), p).await? else { return Err(nf()) };
    Ok(Gate { kind: r.s(0), motion_ok: r.bool(1), gps_ok: r.bool(2), role })
}

/// 앨범 경로는 저장하지 않는다. 새 요청은 매번 멤버십·앨범 소속 검사를 통과해야 한다.
pub(super) fn private(r: ApiResult) -> ApiResult {
    match r {
        Ok(mut resp) => {
            set_header(&mut resp, "Cache-Control", "private, no-store");
            set_header(&mut resp, "Vary", "Cookie");
            Ok(resp)
        }
        Err(e) => Err(e),
    }
}

pub(super) async fn a_thumbnail(Path((aid, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    ctx.q_int("size", 480)?;
    gate(&ctx, aid, &asset_id).await?;
    private(media::thumbnail_with(&ctx, &asset_id, media::ALBUM).await)
}

pub(super) async fn a_mid(Path((aid, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    gate(&ctx, aid, &asset_id).await?;
    private(media::mid_with(&ctx, &asset_id, media::ALBUM).await)
}

pub(super) async fn a_preview(Path((aid, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    gate(&ctx, aid, &asset_id).await?;
    private(media::preview_with(&ctx, &asset_id, media::ALBUM).await)
}

pub(super) async fn a_video(Path((aid, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    if ctx.q("dl").is_some() {
        // 앨범 경로로는 원본 내려받기를 열지 않는다
        return Err(ApiError::new(400, "not supported"));
    }
    let g = gate(&ctx, aid, &asset_id).await?;
    if g.kind != "video" {
        return Err(nf());
    }
    private(media::video_with(&ctx, &asset_id, media::ALBUM).await)
}

pub(super) async fn a_motion(Path((aid, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    if ctx.q("dl").is_some() {
        return Err(ApiError::new(400, "not supported"));
    }
    let g = gate(&ctx, aid, &asset_id).await?;
    if g.kind != "image" || !g.motion_ok {
        return Err(nf());
    }
    private(media::motion_with(&ctx, &asset_id, media::ALBUM).await)
}

pub(super) fn strip_geo(v: &J) -> J {
    match v {
        J::Object(m) => J::Object(
            m.iter()
                .filter(|(k, _)| !re!(r"(?i)(gps|geo|loc|coord|latitude|longitude|iso6709)").is_match(k))
                .map(|(k, x)| (k.clone(), strip_geo(x)))
                .collect(),
        ),
        J::Array(a) => J::Array(a.iter().map(strip_geo).collect()),
        other => other.clone(),
    }
}

/// 상세 정보. 주인 본인이 아니면 파일 이름·폴더·위치를 뺀다 (위치는 승인된 조건이 허용한 경우만).
pub(super) async fn a_info(Path((aid_s, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid_s)?;
    let g = gate(&ctx, aid, &asset_id).await?;
    let resp = media::info_with(&ctx, &asset_id, media::ALBUM).await?;
    if g.role == "owner" || resp.status() != 200 {
        return private(Ok(resp));
    }
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.map_err(|_| ApiError::new(500, "internal error"))?;
    let mut body: J = serde_json::from_slice(&bytes).map_err(|_| ApiError::new(500, "internal error"))?;
    if let Some(o) = body.as_object_mut() {
        for k in ["filename", "folder", "folder_id", "modified_at", "mime", "meta_fix"] {
            o.remove(k);
        }
        if !g.gps_ok {
            o.insert("lat".into(), J::Null);
            o.insert("lon".into(), J::Null);
        }
        let motion_truthy = o.get("motion").map(|m| !(m.is_null() || m == &J::Bool(false) || m.as_object().map(|x| x.is_empty()).unwrap_or(false))).unwrap_or(false);
        if motion_truthy {
            if let Some(m) = o.get_mut("motion").and_then(|m| m.as_object_mut()) {
                m.insert("playbackUrl".into(), J::String(format!("/api/albums/{aid}/assets/{asset_id}/motion")));
            }
        }
        if let Some(v) = o.get_mut("video").and_then(|v| v.as_object_mut()) {
            v.insert("rawTags".into(), J::Null);
            if !g.gps_ok {
                let d = strip_geo(v.get("data").unwrap_or(&J::Null));
                v.insert("data".into(), d);
            }
        }
    }
    private(Ok(json_response(&body)))
}

/// 촬영 당시 날씨·고도. 위치가 공유되지 않은 앨범에서는 위치를 짐작할 수 있는 값을 모두 뺀다.
pub(super) async fn a_environment(Path((aid, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let aid = id_of(&aid)?;
    let g = gate(&ctx, aid, &asset_id).await?;
    if g.role != "owner" && !g.gps_ok {
        let none = json!({"status": "no_location"});
        return private(Ok(json_response(&json!({"weather": none, "altitude": {"exif": none, "terrain": none}, "attribution": "", "enabled": true}))));
    }
    private(super::super::env::album_environment(&ctx, &asset_id).await)
}
