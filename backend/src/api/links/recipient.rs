//! 받은 사람(로그인 없음, 토큰이 권한) 쪽 처리.
//! links.rs 에서 옮겨 왔을 뿐 내용은 같다.
use super::*;

// ---------------------------------------------------------------- 받은 사람 (로그인 없음, 토큰이 권한)

pub(super) async fn link_of(ctx: &Ctx, token: &str, need_unlock: bool) -> ApiResult<Link> {
    if blocked(ctx) {
        return Err(ApiError::new(429, "too many requests"));
    }
    if !re!(r"^[0-9A-Za-z]{6,16}$").is_match(token) {
        return Err(miss(ctx));
    }
    let hit = C.lock().unwrap().links.get(token).filter(|h| h.0 > Instant::now()).map(|h| h.1.clone());
    let link = match hit {
        Some(l) => l,
        None => {
            let conn = ctx.db().await?;
            let r = conn
                .q1(
                    "SELECT id, owner_id, kind, album_id, asset_ids, title, allow_download, pw_hash FROM share_links \
                     WHERE token = %s AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())",
                    crate::args![token],
                )
                .await?;
            let Some(r) = r else {
                C.lock().unwrap().links.remove(token);
                return Err(miss(ctx));
            };
            let l = Link {
                id: r.i64(0),
                owner_id: r.i64(1),
                kind: r.s(2),
                album_id: r.oi64(3),
                asset_ids: uuids_of(&r, 4),
                title: r.os(5).unwrap_or_default(),
                allow_download: r.bool(6),
                pw_hash: r.os(7).filter(|p| !p.is_empty()),
            };
            let mut c = C.lock().unwrap();
            if c.links.len() > 2000 {
                c.links.clear();
            }
            c.links.insert(token.to_string(), (Instant::now() + Duration::from_secs_f64(LINK_TTL), l.clone()));
            l
        }
    };
    if need_unlock {
        if let Some(h) = &link.pw_hash {
            if !unlocked(ctx, token, h) {
                return Err(ApiError::new(401, "password required"));
            }
        }
    }
    Ok(link)
}

pub(super) fn album_params(st: &AppState, l: &Link) -> Vec<(&'static str, Arg)> {
    vec![
        ("aid", l.album_id.into()),
        ("uid", l.owner_id.into()),
        ("stale", st.settings.authz_list_max_stale_seconds.into()),
        ("owner", true.into()),
    ]
}

pub(super) async fn owner_still(ctx: &Ctx, l: &Link) -> ApiResult<bool> {
    let conn = ctx.db().await?;
    Ok(alb::role_of(&conn, l.album_id.unwrap_or(0), l.owner_id).await?.as_deref() == Some("owner"))
}

/// 토큰이 가리키는 사진인지 확인하고 (링크, 종류) 를 돌려준다
pub(super) async fn gate(ctx: &Ctx, token: &str, asset_id: &str) -> ApiResult<(Link, String)> {
    let Some(aid) = parse_uuid_lenient(asset_id) else { return Err(miss(ctx)) };
    let link = link_of(ctx, token, true).await?;
    let ck = (link.id, aid);
    if let Some(k) = C.lock().unwrap().gates.get(&ck).filter(|h| h.0 > Instant::now()).map(|h| h.1.clone()) {
        return Ok((link, k));
    }
    let kind = if link.kind == "assets" {
        let conn = ctx.db().await?;
        conn.q1(
            "SELECT media_type FROM assets WHERE id = %s AND id = ANY(%s::uuid[]) AND status IN ('active', 'processing') AND NOT motion_hidden",
            crate::args![aid, link.asset_ids.clone()],
        )
        .await?
        .map(|r| r.s(0))
    } else if owner_still(ctx, &link).await? {
        let conn = ctx.db().await?;
        let mut p = album_params(&ctx.st, &link);
        p.push(("asset", aid.into()));
        conn.qn1(&alb::gate_sql(), p).await?.map(|r| r.s(0))
    } else {
        None
    };
    let Some(kind) = kind else { return Err(miss(ctx)) };
    let mut c = C.lock().unwrap();
    if c.gates.len() > 20000 {
        c.gates.clear();
    }
    c.gates.insert(ck, (Instant::now() + Duration::from_secs_f64(GATE_TTL), kind.clone()));
    Ok((link, kind))
}

pub(super) fn robots(r: ApiResult) -> ApiResult {
    r.map(|mut resp| {
        set_header(&mut resp, "X-Robots-Tag", "noindex");
        resp
    })
}

pub(super) const PUB_HEADERS: [(&str, &str); 2] = [("Cache-Control", "private, no-store"), ("X-Robots-Tag", "noindex")];

pub(super) async fn link_state(Path(token): Path<String>, ctx: Ctx) -> ApiResult {
    let link = link_of(&ctx, &token, false).await?;
    let locked = link.pw_hash.as_deref().map(|h| !unlocked(&ctx, &token, h)).unwrap_or(false);
    Ok(json_with(&json!({"locked": locked}), &PUB_HEADERS))
}

pub(super) async fn link_unlock(Path(token): Path<String>, ctx: Ctx, body: Bytes) -> ApiResult {
    let UnlockReq { password: pw } = parse_body(&body)?;
    let link = link_of(&ctx, &token, false).await?;
    let Some(stored) = link.pw_hash.clone() else { return Ok(json_with(&json!({"ok": true}), &NO_STORE)) };
    {
        let mut c = C.lock().unwrap();
        let hits: Vec<Instant> = c.pwfails.get(&token).map(|v| v.iter().filter(|t| t.elapsed().as_secs_f64() < PW_FAIL_WINDOW).copied().collect()).unwrap_or_default();
        let n = hits.len();
        c.pwfails.insert(token.clone(), hits);
        if c.pwfails.len() > 5000 {
            c.pwfails.clear();
        }
        if n >= PW_FAIL_LIMIT {
            return Err(ApiError::new(429, "too many attempts").header("Retry-After", "60"));
        }
    }
    let ok = {
        let (pw, stored) = (pw.clone(), stored.clone());
        tokio::task::spawn_blocking(move || check_pw(&pw, &stored)).await.unwrap_or(false)
    };
    if !ok {
        C.lock().unwrap().pwfails.entry(token.clone()).or_default().push(Instant::now());
        let _ = miss(&ctx);
        return Err(ApiError::new(403, "wrong password"));
    }
    let exp = crate::util::now().timestamp() + UNLOCK_SECONDS;
    let mut resp = json_with(&json!({"ok": true}), &NO_STORE);
    set_cookie(
        &mut resp,
        &unlock_cookie(&token),
        &format!("{exp}.{}", unlock_sig(&ctx.st.settings.session_secret, &token, &stored, exp)),
        Some(UNLOCK_SECONDS),
        &format!("/api/s/{token}"),
        true,
        ctx.st.settings.cookie_secure,
        "lax",
    );
    Ok(resp)
}

pub(super) async fn link_items(Path(token): Path<String>, ctx: Ctx) -> ApiResult {
    let cursor = ctx.q("cursor");
    if cursor.as_ref().map(|c| c.chars().count() > 200).unwrap_or(false) {
        return Err(ApiError::unprocessable("cursor: too long"));
    }
    let cursor = cursor.filter(|c| !c.is_empty());
    let link = link_of(&ctx, &token, true).await?;
    let first = cursor.is_none();
    let st = &ctx.st;
    // (id, 종류, 너비, 높이, 시각, 길이, placeholder)
    type Item = (Uuid, String, J, J, Option<chrono::DateTime<chrono::Utc>>, J, Option<Vec<u8>>);
    let mut items: Vec<Item> = Vec::new();
    let mut more = false;
    let mut nxt = J::Null;
    let total: J;
    let title: String;
    {
        let conn = ctx.db().await?;
        if link.kind == "assets" {
            let rows = conn
                .q(
                    "SELECT a.id, a.media_type, a.width, a.height, a.effective_time, m.duration_seconds, a.placeholder FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id \
                     WHERE a.id = ANY(%s::uuid[]) AND a.status IN ('active', 'processing') AND NOT a.motion_hidden AND a.media_type IN ('image', 'video') \
                     ORDER BY a.effective_time DESC NULLS LAST, a.id DESC",
                    crate::args![link.asset_ids.clone()],
                )
                .await?;
            for r in &rows {
                items.push((r.uuid(0), r.s(1), r.v(2).to_json(), r.v(3).to_json(), r.ots(4), r.v(5).to_json(), r.obytes(6)));
            }
            total = J::from(rows.len());
            title = if link.title.is_empty() { "공유한 사진".into() } else { link.title.clone() };
        } else {
            if !owner_still(&ctx, &link).await? {
                return Err(miss(&ctx));
            }
            let after = match &cursor {
                Some(c) => Some(decode_cursor(c)?),
                None => None,
            };
            let mut p = album_params(st, &link);
            p.push(("n", (PAGE + 1).into()));
            let mut clause = "";
            if let Some((t, id)) = after {
                clause = "AND (v.t, v.asset_id) < (%(after_t)s, %(after_id)s)";
                p.push(("after_t", t.into()));
                p.push(("after_id", id.into()));
            }
            let rs = conn.qn(&alb::items_sql(clause), p).await?;
            total = if first { conn.qn1(&alb::count_sql(), album_params(st, &link)).await?.map(|r| J::from(r.i64(0))).unwrap_or(J::Null) } else { J::Null };
            more = rs.len() as i64 > PAGE;
            let rs = &rs[..rs.len().min(PAGE as usize)];
            for r in rs {
                items.push((r.uuid(0), r.s(1), r.v(2).to_json(), r.v(3).to_json(), r.ots(4), r.v(5).to_json(), r.obytes(8)));
            }
            if more {
                if let Some(l) = rs.last() {
                    nxt = J::String(encode_cursor(&l.ts(4), &l.uuid(0)));
                }
            }
            let name = conn.q1("SELECT name FROM albums WHERE id = %s", crate::args![link.album_id]).await?;
            title = if !link.title.is_empty() { link.title.clone() } else { name.map(|n| n.s(0)).unwrap_or_else(|| "공유한 앨범".into()) };
        }
        if first {
            conn.exec("UPDATE share_links SET views = views + 1, last_viewed_at = now() WHERE id = %s", crate::args![link.id]).await?;
        }
    }
    let live: HashSet<Uuid> = if items.is_empty() {
        HashSet::new()
    } else {
        let conn = ctx.db().await?;
        let ids: Vec<Uuid> = items.iter().map(|i| i.0).collect();
        conn.q("SELECT id FROM assets WHERE id = ANY(%s::uuid[]) AND motion_status = 'supported'", crate::args![ids]).await?.iter().map(|r| r.uuid(0)).collect()
    };
    let out: Vec<J> = items
        .iter()
        .map(|(id, kind, w, h, t, d, ph)| {
            json!({"id": id.to_string(), "type": kind, "width": w, "height": h, "taken_at": iso_z_opt(*t),
                   "duration": if kind == "video" { d.clone() } else { J::Null }, "placeholder": ph_url(ph.clone()),
                   "live": kind == "image" && live.contains(id)})
        })
        .collect();
    let body = json!({
        "title": title, "kind": link.kind, "total": total, "allow_download": link.allow_download, "items": out,
        "next_cursor": if link.kind == "album" && more { nxt } else { J::Null },
    });
    Ok(json_with(&body, &PUB_HEADERS))
}

/// 링크 화면의 정보 카드. 위치·파일 이름·폴더·태그·앨범은 내보내지 않는다. 보기만 허용한 링크는 날짜·기기·해상도만.
pub(super) async fn link_info(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let (link, _k) = gate(&ctx, &token, &asset_id).await?;
    let aid = parse_uuid_lenient(&asset_id).ok_or_else(ApiError::not_found)?;
    let conn = ctx.db().await?;
    let Some(r) = conn
        .q1(
            "SELECT a.media_type, a.file_size, a.mime_type, a.width, a.height, a.effective_time, m.camera_make, m.camera_model, m.lens_model, \
             m.iso, m.aperture, m.shutter_speed, m.focal_length, m.duration_seconds FROM assets a LEFT JOIN asset_metadata m ON m.asset_id = a.id WHERE a.id = %s",
            crate::args![aid],
        )
        .await?
    else {
        return Err(ApiError::not_found());
    };
    let kind = r.s(0);
    let cam: Vec<String> = [r.os(6), r.os(7)].into_iter().flatten().filter(|x| !x.is_empty()).collect();
    let mut body = json!({
        "type": kind, "width": r.v(3).to_json(), "height": r.v(4).to_json(), "taken_at": iso_z_opt(r.ots(5)),
        "camera": if cam.is_empty() { J::Null } else { J::String(cam.join(" ")) },
        "duration": if kind == "video" { r.v(13).to_json() } else { J::Null }, "full": link.allow_download,
    });
    if link.allow_download {
        let o = body.as_object_mut().unwrap();
        o.insert("size".into(), r.v(1).to_json());
        o.insert("mime".into(), r.v(2).to_json());
        o.insert("lens".into(), r.v(8).to_json());
        o.insert("iso".into(), r.v(9).to_json());
        o.insert("aperture".into(), r.v(10).to_json());
        o.insert("shutter".into(), r.v(11).to_json());
        o.insert("focal".into(), r.v(12).to_json());
    }
    Ok(json_with(&body, &PUB_HEADERS))
}

pub(super) async fn link_thumb(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    ctx.q_int("size", 480)?;
    gate(&ctx, &token, &asset_id).await?;
    robots(media::thumbnail_with(&ctx, &asset_id, media::PUBLIC).await)
}

pub(super) async fn link_mid(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    gate(&ctx, &token, &asset_id).await?;
    robots(media::mid_with(&ctx, &asset_id, media::PUBLIC).await)
}

pub(super) async fn link_video(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let (_l, kind) = gate(&ctx, &token, &asset_id).await?;
    if kind != "video" {
        return Err(ApiError::not_found());
    }
    robots(media::video_with(&ctx, &asset_id, media::PUBLIC).await)
}

/// 라이브/모션 포토의 영상. 재생만 하므로 내려받기를 막은 링크에서도 열린다.
pub(super) async fn link_motion(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let (_l, kind) = gate(&ctx, &token, &asset_id).await?;
    if kind != "image" {
        return Err(ApiError::not_found());
    }
    robots(media::motion_with(&ctx, &asset_id, media::PUBLIC).await)
}

pub(super) async fn link_original(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let (link, _k) = gate(&ctx, &token, &asset_id).await?;
    if !link.allow_download {
        return Err(ApiError::new(403, "download not allowed"));
    }
    robots(media::original_with(&ctx, &asset_id, media::PUBLIC).await)
}

pub(super) async fn link_convert(Path((token, asset_id)): Path<(String, String)>, ctx: Ctx) -> ApiResult {
    let (link, _k) = gate(&ctx, &token, &asset_id).await?;
    if !link.allow_download {
        return Err(ApiError::new(403, "download not allowed"));
    }
    robots(media::convert_with(&ctx, &asset_id, media::PUBLIC).await)
}

