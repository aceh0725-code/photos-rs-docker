//! 공유 링크 압축 파일로 받기.
//! links.rs 에서 옮겨 왔을 뿐 내용은 같다.
use super::*;

// ---------------------------------------------------------------- 압축 파일로 받기

pub(super) type Chunks = futures::stream::BoxStream<'static, Result<Bytes, ()>>;

/// media 서버에 서명한 요청을 보내 내용 흐름을 받는다. 200 이 아니면 None.
pub(super) async fn signed_stream(st: &AppState, kind: &str, asset_id: &str, extra: &[(&str, &str)]) -> Option<Chunks> {
    use futures::StreamExt;
    let s = &st.settings;
    let exp = crate::util::now().timestamp() + stream::SIGN_TTL;
    let mut q: Vec<(String, String)> = vec![("exp".into(), exp.to_string()), ("sig".into(), stream::sign(&s.session_secret, kind, asset_id, exp))];
    for (k, v) in extra {
        q.push((k.to_string(), v.to_string()));
    }
    let qs: String = form_urlencoded::Serializer::new(String::new()).extend_pairs(q.iter()).finish();
    let url = format!("{}/stream/{kind}/{asset_id}?{qs}", s.media_url.trim_end_matches('/'));
    let first = Duration::from_secs(if kind == "live" { 180 } else { 30 });
    let r = tokio::time::timeout(first, st.http.get(&url).send()).await.ok()?.ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    Some(r.bytes_stream().map(|c| c.map_err(|_| ())).boxed())
}

pub(super) fn file_chunks(mut f: std::fs::File, offset: u64, length: u64) -> Chunks {
    use futures::StreamExt;
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, ()>>(4);
    tokio::task::spawn_blocking(move || {
        use std::io::{Read, Seek, SeekFrom};
        if f.seek(SeekFrom::Start(offset)).is_err() {
            let _ = tx.blocking_send(Err(()));
            return;
        }
        let mut left = length;
        let mut buf = vec![0u8; stream::CHUNK];
        while left > 0 {
            let n = buf.len().min(left as usize);
            match f.read(&mut buf[..n]) {
                Ok(0) => break,
                Ok(k) => {
                    left -= k as u64;
                    if tx.blocking_send(Ok(Bytes::copy_from_slice(&buf[..k]))).is_err() {
                        return;
                    }
                }
                Err(_) => {
                    let _ = tx.blocking_send(Err(()));
                    return;
                }
            }
        }
    });
    tokio_stream_from(rx).boxed()
}

pub(super) fn tokio_stream_from(mut rx: tokio::sync::mpsc::Receiver<Result<Bytes, ()>>) -> impl futures::Stream<Item = Result<Bytes, ()>> {
    futures::stream::poll_fn(move |cx| rx.poll_recv(cx))
}

pub(super) fn last_name(p: &str) -> String {
    p.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string()
}

pub(super) fn stem(p: &str) -> String {
    let n = last_name(p);
    match n.rfind('.') {
        Some(i) if i > 0 => n[..i].to_string(),
        _ => n,
    }
}

/// 받는 기기에 맞게 바꾼 라이브/모션 포토 [(이름, 내용)]. 바꿀 필요가 없거나 못 바꾸면 None (원본을 담는다).
pub(super) async fn converted(ctx: &Ctx, asset_id: &str, target: &str) -> Option<Vec<(String, Chunks)>> {
    use futures::StreamExt;
    if !["galaxy", "iphone", "pc"].contains(&target) {
        return None;
    }
    let st = &ctx.st;
    let row = media::authorized_row(ctx, asset_id, stream::MOTION_SQL, media::PUBLIC).await.ok()?;
    // 0.85.4: 이미 아이폰 형식(사진 + 짝 MOV)이라 바꿀 것이 없으면 "pc" 처럼 원본 사진 + 원본 MOV 를 담는다 (예전에는 사진만 담겼다)
    let target = if target == "iphone" && crate::media_server::plan(&row, "iphone").is_err() && crate::media_server::plan(&row, "pc").is_ok() { "pc" } else { target };
    let parts = crate::media_server::plan(&row, target).ok()?;
    let rel = row.s(2);
    let pair = row.os(14);
    let mut out = Vec::new();
    for part in parts {
        let mut fname = if part == "still" {
            last_name(&rel)
        } else if target == "pc" && pair.as_deref().map(|p| !p.is_empty()).unwrap_or(false) {
            last_name(pair.as_deref().unwrap())
        } else {
            format!("{}.MOV", stem(&rel))
        };
        if !st.settings.media_url.is_empty() {
            let got = signed_stream(st, "live", asset_id, &[("target", target), ("part", part)]).await?;
            out.push((fname, got));
        } else {
            let settings = st.settings.clone();
            let (id, t, p) = (asset_id.to_string(), target.to_string(), part.to_string());
            let row2 = media::authorized_row(ctx, asset_id, stream::MOTION_SQL, media::PUBLIC).await.ok()?;
            let res = tokio::task::spawn_blocking(move || crate::media_server::convert(&settings, &id, &row2, &t, &p)).await.ok()?.ok()?;
            fname = res.3;
            out.push((fname, futures::stream::once(async move { Ok(res.0) }).boxed()));
        }
    }
    Some(out)
}

/// (이름, 내용). 링크 확인을 먼저 거친 사진만 넘어온다.
pub(super) async fn source(ctx: &Ctx, asset_id: &str) -> ApiResult<(String, Chunks)> {
    let st = &ctx.st;
    let row = media::authorized_row(ctx, asset_id, stream::VIDEO_SQL, media::PUBLIC).await?;
    let name = last_name(&row.s(2));
    if !st.settings.media_url.is_empty() {
        let Some(got) = signed_stream(st, "original", asset_id, &[]).await else { return Err(ApiError::new(502, "media unavailable")) };
        return Ok((name, got));
    }
    let t = stream::original_target(&st.settings, asset_id, &row)?;
    Ok((name, file_chunks(t.file, t.offset, t.length)))
}

pub(super) fn clone_ctx(ctx: &Ctx) -> Ctx {
    Ctx {
        st: ctx.st.clone(),
        method: ctx.method.clone(),
        uri: ctx.uri.clone(),
        headers: ctx.headers.clone(),
        query: ctx.query.clone(),
        client_ip: ctx.client_ip.clone(),
        cookie_map: Default::default(),
    }
}

/// 고른 사진을 압축 파일 하나로 (다시 압축하지 않는다). target=galaxy|iphone|pc 이면 라이브/모션 포토는 그 기기 형식으로 바꿔 담는다.
pub(super) async fn link_zip(Path(token): Path<String>, ctx: Ctx) -> ApiResult {
    let Some(ids) = ctx.q("ids") else { return Err(ApiError::unprocessable("ids: field required")) };
    if ids.chars().count() > ZIP_MAX * 37 {
        return Err(ApiError::unprocessable("ids: too long"));
    }
    let target = ctx.q("target").unwrap_or_default();
    if target.chars().count() > 8 {
        return Err(ApiError::unprocessable("target: too long"));
    }
    let mut wanted: Vec<String> = Vec::new();
    for i in ids.split(',') {
        let Some(u) = parse_uuid_lenient(i.trim()) else { return Err(miss(&ctx)) };
        let u = u.to_string();
        if !wanted.contains(&u) {
            wanted.push(u);
        }
    }
    if wanted.is_empty() || wanted.len() > ZIP_MAX {
        return Err(ApiError::new(422, format!("1..{ZIP_MAX} ids")));
    }
    let link = link_of(&ctx, &token, true).await?;
    if !link.allow_download {
        return Err(ApiError::new(403, "download not allowed"));
    }
    for u in &wanted {
        gate(&ctx, &token, u).await?; // 하나라도 이 링크 밖이면 전체가 404
    }
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    let c2 = clone_ctx(&ctx);
    tokio::spawn(async move {
        use futures::StreamExt;
        let ctx = c2;
        let mut z = crate::zipstream::ZipWriter::new();
        let mut used: HashSet<String> = HashSet::new();
        for u in &wanted {
            if gate(&ctx, &token, u).await.is_err() {
                let _ = tx.send(Err(std::io::Error::other("gate"))).await;
                return;
            }
            let files = match converted(&ctx, u, &target).await {
                Some(f) => f,
                None => match source(&ctx, u).await {
                    Ok(f) => vec![f],
                    Err(_) => continue,
                },
            };
            for (name, mut chunks) in files {
                let (base, ext) = match name.rfind('.') {
                    Some(i) => (name[..i].to_string(), name[i + 1..].to_string()),
                    None => (name.clone(), String::new()),
                };
                let mut n = name.clone();
                let mut k = 1;
                while used.contains(&n.to_lowercase()) {
                    n = format!("{base}-{k}{}", if ext.is_empty() { String::new() } else { format!(".{ext}") });
                    k += 1;
                }
                used.insert(n.to_lowercase());
                if tx.send(Ok(Bytes::from(z.start(&n)))).await.is_err() {
                    return;
                }
                while let Some(c) = chunks.next().await {
                    match c {
                        Ok(b) => {
                            z.data(&b);
                            if tx.send(Ok(b)).await.is_err() {
                                return;
                            }
                        }
                        Err(_) => {
                            let _ = tx.send(Err(std::io::Error::other("read"))).await;
                            return;
                        }
                    }
                }
                if tx.send(Ok(Bytes::from(z.end()))).await.is_err() {
                    return;
                }
            }
        }
        let _ = tx.send(Ok(Bytes::from(z.finish()))).await;
    });
    let mut rx = rx;
    let body = Body::from_stream(futures::stream::poll_fn(move |cx| rx.poll_recv(cx)));
    let resp = Response::builder()
        .status(200)
        .header("Content-Type", "application/zip")
        .header("Content-Disposition", "attachment; filename=\"photos.zip\"")
        .header("Cache-Control", "private, no-store")
        .header("X-Robots-Tag", "noindex")
        .body(body)
        .unwrap();
    Ok(resp)
}

/// 받은 사람이 여는 화면 (정적 파일 하나)
pub(super) async fn share_page(Path(_token): Path<String>, ctx: Ctx) -> ApiResult {
    let root = &ctx.st.settings.web_dist;
    if root.is_empty() {
        return Err(ApiError::not_found());
    }
    let f = std::path::Path::new(root).join("share.html");
    let Ok(data) = tokio::fs::read(&f).await else { return Err(ApiError::not_found()) };
    let resp = Response::builder()
        .status(200)
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Length", data.len())
        .header("Cache-Control", "no-store")
        .header("X-Robots-Tag", "noindex")
        .header("Referrer-Policy", "no-referrer")
        .body(if ctx.is_head() { Body::empty() } else { Body::from(data) })
        .unwrap();
    Ok(resp)
}

