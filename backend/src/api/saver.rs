//! 0.81.0 설정 > 저장공간 절약: 중복 의심 · 큰 파일 · RAW.
//! DB(색인)만 읽는다. 파일을 열거나 해시를 재지 않으므로 NAS 디스크를 깨우지 않는다.
//! 여기서는 아무것도 지우지 않는다. 사용자가 고른 사진만 기존 /api/assets/delete(권한·읽기 전용 확인 포함)로 지운다.
use std::collections::HashMap;

use axum::routing::get;
use axum::Router;
use serde_json::{json, Value as J};
use uuid::Uuid;

use super::favorites::vscope;
use super::timeline as tl;
use crate::db::{Arg, RowExt};
use crate::web::*;

const NO_STORE: [(&str, &str); 1] = [("Cache-Control", "private, no-store")];
/// "큰 파일"로 세는 최소 크기 (50MB)
const BIG_MIN: i64 = 50_000_000;
/// 색인되는 RAW 는 DNG 뿐이다 (filters.rs IMAGE_EXTENSIONS). 다른 RAW 형식은 색인 대상이 아니라 목록에 없다.
const RAW_SQL: &str = "lower(a.filename) LIKE '%%.dng'";

/// 보이는(권한 있는, 보이는 폴더 범위 안) 사진만
const VIS: &str = "FROM asset_vis v JOIN assets a ON a.id = v.asset_id \
JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
     AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
WHERE a.file_size > 0 {scope}";

/// 중복 의심: 크기가 같고, 촬영 시각(없으면 파일 이름)과 가로·세로가 같은 사진 묶음.
/// 내용을 비교한 것은 아니라 "의심"이다. 묶음 안 순서는 먼저 들어온 것부터.
fn dup_groups_sql() -> String {
    format!(
        "WITH vis AS (SELECT a.id, a.file_size, COALESCE(a.capture_time::text, 'n:' || regexp_replace(lower(a.filename), ' \\(\\d+\\)(\\.[^.]*)$', '\\1')) k, a.width, a.height, a.created_at {VIS}), \
         g AS (SELECT file_size, k, width, height, count(*) n FROM vis GROUP BY 1, 2, 3, 4 HAVING count(*) > 1)"
    )
    .replace("{scope}", &vscope())
}

/// 연속 촬영(0.83.0): 같은 폴더·같은 카메라에서 앞 사진과 2초 안에 이어 찍은 사진 묶음. 촬영 시각이 있는 사진만.
/// 내용을 비교한 것은 아니다. `r` 은 사진마다의 묶음 표시, `g` 는 두 장 이상인 묶음.
fn near_groups_sql() -> String {
    "WITH vis AS (SELECT a.id, a.file_size, a.folder_id, a.capture_time t, COALESCE(m.camera_model, '') cam \
              FROM asset_vis v JOIN assets a ON a.id = v.asset_id LEFT JOIN asset_metadata m ON m.asset_id = a.id \
              JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
                   AND u.checked_at > now() - make_interval(secs => %(stale)s::float8) \
              WHERE a.file_size > 0 AND a.media_type = 'image' AND a.capture_time IS NOT NULL {scope}), \
         s AS (SELECT *, CASE WHEN t - lag(t) OVER w <= interval '2 seconds' THEN 0 ELSE 1 END brk FROM vis \
               WINDOW w AS (PARTITION BY folder_id, cam ORDER BY t, id)), \
         r AS (SELECT *, sum(brk) OVER (PARTITION BY folder_id, cam ORDER BY t, id) run FROM s), \
         g AS (SELECT folder_id, cam, run, count(*) n, max(t) last, sum(file_size) - max(file_size) spare FROM r GROUP BY 1, 2, 3 HAVING count(*) > 1)"
    .replace("{scope}", &vscope())
}

pub fn routes() -> Router {
    Router::new().route("/api/saver/summary", get(summary)).route("/api/saver/list", get(list))
}

fn base_params(ctx: &Ctx, uid: i64) -> Vec<(&'static str, Arg)> {
    vec![("uid", uid.into()), ("stale", ctx.st.settings.authz_list_max_stale_seconds.into()), ("skeys", ctx.scope_keys().into())]
}

async fn summary(ctx: Ctx) -> ApiResult {
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let p = base_params(&ctx, s.user_id);
    let dup = conn
        .qn1(&format!("{} SELECT count(*), COALESCE(sum(n), 0)::bigint, COALESCE(sum(file_size * (n - 1)), 0)::bigint FROM g", dup_groups_sql()), p.clone())
        .await?;
    let vis = VIS.replace("{scope}", &vscope());
    let big = conn
        .qn1(&format!("SELECT count(*), COALESCE(sum(a.file_size), 0)::bigint {vis} AND a.file_size >= %(big)s"), {
            let mut q = p.clone();
            q.push(("big", BIG_MIN.into()));
            q
        })
        .await?;
    let raw = conn.qn1(&format!("SELECT count(*), COALESCE(sum(a.file_size), 0)::bigint {vis} AND {RAW_SQL}"), p.clone()).await?;
    let near = conn
        .qn1(&format!("{} SELECT count(*), COALESCE(sum(n), 0)::bigint, COALESCE(sum(spare), 0)::bigint FROM g", near_groups_sql()), p.clone())
        .await?;
    let two = |r: &Option<_>| -> J {
        match r {
            Some(r) => json!({"files": RowExt::i64(r, 0), "bytes": RowExt::i64(r, 1)}),
            None => json!({"files": 0, "bytes": 0}),
        }
    };
    let dupj = match &dup {
        Some(r) => json!({"groups": r.i64(0), "files": r.i64(1), "bytes": r.i64(2)}),
        None => json!({"groups": 0, "files": 0, "bytes": 0}),
    };
    let nearj = match &near {
        Some(r) => json!({"groups": r.i64(0), "files": r.i64(1), "bytes": r.i64(2)}),
        None => json!({"groups": 0, "files": 0, "bytes": 0}),
    };
    Ok(json_with(&json!({"near": nearj, "dup": dupj, "big": two(&big), "raw": two(&raw), "big_min": BIG_MIN}), &NO_STORE))
}

async fn list(ctx: Ctx) -> ApiResult {
    let kind = ctx.q("kind").unwrap_or_default();
    if !["dup", "near", "big", "raw"].contains(&kind.as_str()) {
        return Err(ApiError::unprocessable("kind: dup | near | big | raw"));
    }
    // 중복·연속 촬영은 묶음 단위로 넘긴다
    let grouped = kind == "dup" || kind == "near";
    let offset = ctx.q_int_range("offset", 0, 0, 200000)?;
    let limit = ctx.q_int_range("limit", 60, 1, 200)?;
    let conn = ctx.db().await?;
    let s = ctx.require_session(&conn).await?;
    let mut p = base_params(&ctx, s.user_id);
    p.push(("n", (limit + 1).into()));
    p.push(("off", offset.into()));
    let vis = VIS.replace("{scope}", &vscope());
    // (id, 묶음 번호)
    let picked: Vec<(Uuid, i64)> = if kind == "dup" {
        // limit/offset 은 묶음 수. 묶음은 아낄 수 있는 용량이 큰 것부터.
        let sql = format!(
            "{}, gp AS (SELECT file_size, k, width, height, row_number() OVER (ORDER BY file_size * (n - 1) DESC, file_size DESC, k) gi FROM g \
             ORDER BY gi LIMIT %(n)s OFFSET %(off)s) \
             SELECT vis.id, gp.gi FROM vis JOIN gp ON gp.file_size = vis.file_size AND gp.k = vis.k \
             AND gp.width IS NOT DISTINCT FROM vis.width AND gp.height IS NOT DISTINCT FROM vis.height \
             ORDER BY gp.gi, vis.created_at, vis.id",
            dup_groups_sql()
        );
        conn.qn(&sql, p).await?.iter().map(|r| (r.uuid(0), r.i64(1))).collect()
    } else if kind == "near" {
        // 최근에 찍은 묶음부터, 묶음 안은 찍은 순서
        let sql = format!(
            "{}, gp AS (SELECT folder_id, cam, run, row_number() OVER (ORDER BY last DESC, folder_id, cam, run) gi FROM g \
             ORDER BY gi LIMIT %(n)s OFFSET %(off)s) \
             SELECT r.id, gp.gi FROM r JOIN gp USING (folder_id, cam, run) ORDER BY gp.gi, r.t, r.id",
            near_groups_sql()
        );
        conn.qn(&sql, p).await?.iter().map(|r| (r.uuid(0), r.i64(1))).collect()
    } else {
        let cond = if kind == "big" { "AND a.file_size >= %(big)s".to_string() } else { format!("AND {RAW_SQL}") };
        if kind == "big" {
            p.push(("big", BIG_MIN.into()));
        }
        let sql = format!("SELECT a.id {vis} {cond} ORDER BY a.file_size DESC, a.id LIMIT %(n)s OFFSET %(off)s");
        conn.qn(&sql, p).await?.iter().enumerate().map(|(i, r)| (r.uuid(0), i as i64)).collect()
    };
    let (more, picked) = if grouped {
        let groups: std::collections::BTreeSet<i64> = picked.iter().map(|x| x.1).collect();
        let more = groups.len() as i64 > limit;
        let last = groups.iter().nth(limit as usize).copied();
        (more, picked.into_iter().filter(|x| Some(x.1) != last).collect::<Vec<_>>())
    } else {
        let more = picked.len() as i64 > limit;
        (more, picked.into_iter().take(limit as usize).collect())
    };
    let ids: Vec<Uuid> = picked.iter().map(|x| x.0).collect();
    let rows = tl::rows_for(&conn, &ids).await?;
    let by: HashMap<Uuid, &tl::TRow> = rows.iter().map(|r| (r.id, r)).collect();
    let srcs: HashMap<&str, &crate::config::Source> = ctx.st.settings.sources.iter().map(|x| (x.key.as_str(), x)).collect();
    let mut items = Vec::new();
    for (id, g) in &picked {
        let Some(r) = by.get(id) else { continue };
        let mut j = tl::item_json(r);
        let (dir, name) = match r.rel.rfind('/') {
            Some(i) => (&r.rel[..i], &r.rel[i + 1..]),
            None => ("", r.rel.as_str()),
        };
        let src = srcs.get(r.source_key.as_str());
        let root = src.map(|x| super::folders::path_label(x, &s.account)).unwrap_or_else(|| r.source_key.clone());
        // 0.82.0: 개인 폴더(homes, library)의 경로는 맨 앞이 계정 이름이다. 이름표(homes/<아이디>, library)와 겹치지 않게 뺀다
        // (예전에는 "homes/admin/admin/Photos" 처럼 보였다)
        let dir = match src {
            Some(x) if x.local || x.type_ == "homes" || x.type_ == "home" => {
                let (first, rest) = dir.split_once('/').unwrap_or((dir, ""));
                if first.eq_ignore_ascii_case(&s.account) { rest } else { dir }
            }
            _ => dir,
        };
        j["size"] = json!(r.size);
        j["name"] = json!(name);
        j["where"] = json!(if dir.is_empty() { root } else { format!("{root}/{dir}") });
        if grouped {
            j["group"] = json!(g);
        }
        items.push(j);
    }
    Ok(json_with(&json!({"kind": kind, "items": items, "more": more, "next_offset": offset + limit}), &NO_STORE))
}

#[cfg(test)]
mod tests {
    #[test]
    fn dup_sql_scoped() {
        let s = super::dup_groups_sql();
        assert!(s.contains("HAVING count(*) > 1") && s.contains("skeys") && !s.contains("{scope}"));
        let n = super::near_groups_sql();
        assert!(n.contains("HAVING count(*) > 1") && n.contains("skeys") && !n.contains("{scope}"));
    }
}
