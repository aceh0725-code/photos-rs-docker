//! 촬영 정보(EXIF) 검색 (0.62.2): 제조사·기기·렌즈 이름으로 찾는다. 공통 검색 창의 추천에서 쓴다.
//! 값은 asset_metadata 의 camera_make / camera_model / lens_model 이고, 사진 목록은 태그·즐겨찾기와 같은 접근 검사를 지난다.
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::favorites::{page_args, vscope};
use super::folders::like;
use super::timeline::{self as tl, decode_cursor, encode_cursor};
use crate::db::{Arg, RowExt};
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
const ACCESS: &str = "JOIN asset_vis v ON v.asset_id = m.asset_id \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)";

pub fn routes() -> Router {
    Router::new().route("/api/exif/suggest", get(suggest)).route("/api/exif/items", get(items))
}

fn col(kind: &str) -> Option<&'static str> {
    match kind {
        "make" => Some("camera_make"),
        "model" => Some("camera_model"),
        "lens" => Some("lens_model"),
        _ => None,
    }
}

/// q 가 들어간 제조사·기기·렌즈 이름 (많이 찍은 순, 분류마다 최대 3개)
async fn suggest(ctx: Ctx) -> ApiResult {
    let q = ctx.q("q").filter(|x| !x.trim().is_empty()).ok_or_else(|| ApiError::unprocessable("q: field required"))?;
    if q.chars().count() > 100 {
        return Err(ApiError::unprocessable("q: too long"));
    }
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let pat = format!("%{}%", like(q.trim()));
    // 0.88.19 (앱 요청): 한글 브랜드("소니"→SONY)와 판매 이름("갤럭시 S23"→SM-S911N…)으로도 찾는다. value 는 DB 값 그대로, 보일 이름은 label.
    crate::devnames::ensure(&ctx.st).await;
    let brands: Vec<String> = crate::devnames::brand_makes(q.trim()).into_iter().map(|b| format!("%{}%", like(b))).collect();
    let codes = crate::devnames::codes_for(q.trim(), 3000);
    let tr = crate::devnames::translate(q.trim());
    let pat2 = (tr != q.trim().to_lowercase()).then(|| format!("%{}%", like(tr.trim())));
    let mut out: Vec<J> = Vec::new();
    for kind in ["make", "model", "lens"] {
        let c = col(kind).unwrap_or("camera_make");
        let mut extra = match kind {
            "make" if !brands.is_empty() => format!(" OR m.{c} ILIKE ANY(%(brands)s)"),
            "model" if !codes.is_empty() => format!(" OR upper(m.{c}) = ANY(%(codes)s)"),
            _ => String::new(),
        };
        if kind == "model" && pat2.is_some() {
            extra.push_str(&format!(" OR m.{c} ILIKE %(pat2)s ESCAPE '\\'"));
        }
        let sql = format!(
            "SELECT m.{c}, count(*) FROM asset_metadata m {ACCESS} WHERE m.{c} IS NOT NULL AND m.{c} <> '' AND (m.{c} ILIKE %(pat)s ESCAPE '\\'{extra}) {} \
             GROUP BY m.{c} ORDER BY count(*) DESC, m.{c} LIMIT 3",
            vscope()
        );
        let mut p: Vec<(&str, Arg)> = vec![
            ("uid", s.user_id.into()),
            ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()),
            ("pat", pat.clone().into()),
            ("skeys", ctx.scope_keys().into()),
        ];
        if extra.contains("brands") {
            p.push(("brands", brands.clone().into()));
        }
        if extra.contains("codes") {
            p.push(("codes", codes.clone().into()));
        }
        if extra.contains("pat2") {
            p.push(("pat2", pat2.clone().into()));
        }
        for r in conn.qn(&sql, p).await? {
            let v = r.s(0);
            let label = if kind == "model" { crate::devnames::name(None, Some(&v)) } else { None };
            out.push(json!({"kind": kind, "value": v, "count": r.i64(1), "label": label}));
        }
    }
    Ok(json_with(&json!({"values": out}), &NO_STORE))
}

/// 그 값을 가진 사진 (최신순)
async fn items(ctx: Ctx) -> ApiResult {
    let kind = ctx.q("kind").unwrap_or_default();
    let Some(c) = col(&kind) else { return Err(ApiError::unprocessable("kind: invalid")) };
    let value = ctx.q("value").filter(|x| !x.is_empty()).ok_or_else(|| ApiError::unprocessable("value: field required"))?;
    if value.chars().count() > 200 {
        return Err(ApiError::unprocessable("value: too long"));
    }
    let (cursor, limit) = page_args(&ctx)?;
    let after = match &cursor {
        Some(c) => Some(decode_cursor(c)?),
        None => None,
    };
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut p: Vec<(&str, Arg)> = vec![
        ("uid", s.user_id.into()),
        ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()),
        ("val", value.into()),
        ("n", (limit + 1).into()),
        ("skeys", ctx.scope_keys().into()),
    ];
    let mut clause = "";
    if let Some((t, id)) = after {
        clause = "AND (v.t, v.asset_id) < (%(after_t)s, %(after_id)s)";
        p.push(("after_t", t.into()));
        p.push(("after_id", id.into()));
    }
    let sql = format!(
        "SELECT v.asset_id, v.t FROM asset_metadata m {ACCESS} WHERE m.{c} = %(val)s {} {clause} ORDER BY v.t DESC, v.asset_id DESC LIMIT %(n)s",
        vscope()
    );
    let order: Vec<Uuid> = conn.qn(&sql, p).await?.iter().map(|r| r.uuid(0)).collect();
    let rows = tl::rows_for(&conn, &order).await?;
    let more = rows.len() as i64 > limit;
    let page = &rows[..rows.len().min(limit as usize)];
    let next = if more { page.last().map(|r| J::String(encode_cursor(&r.t, &r.id))).unwrap_or(J::Null) } else { J::Null };
    let out: Vec<J> = page.iter().map(tl::item_json).collect();
    Ok(json_with(&json!({"items": out, "next_cursor": next, "timezone": ctx.st.settings.app_timezone}), &NO_STORE))
}
