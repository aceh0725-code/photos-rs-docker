//! 촬영 환경 통계의 공통 범위 (예전 api/envstats.py 의 Scope). 지금은 발견 > 기록이 쓴다.
use axum::Router;

use crate::db::Arg;
use crate::web::SCOPE_SQL;

pub const TERRAIN_OK: &str = "e.elevation_status = 'linked' AND el.elevation_m IS NOT NULL";
pub const WX_OK: &str = "e.weather_status = 'linked'";
const ACCESS: &str = "JOIN user_folder_access u ON u.folder_id = v.folder_id AND u.user_id = %(uid)s AND u.allowed \
AND u.checked_at > now() - make_interval(secs => %(stale)s::float8)";

pub fn routes() -> Router {
    Router::new()
}

/// 권한 + 보기 범위. 별칭: v 보이는 사진, m 메타데이터, e 환경 연결, el 지형 고도.
pub struct Scope {
    pub params: Vec<(&'static str, Arg)>,
    pub with_: String,
    pub base: String,
    pub where_: String,
}

impl Scope {
    pub fn new(uid: i64, stale: f64, skeys: Option<Vec<String>>) -> Self {
        let where_ = SCOPE_SQL.replace("a.source_key", "v.source_key").replacen("AND (", "(", 1);
        let base = format!(
            "asset_vis v {ACCESS} LEFT JOIN asset_metadata m ON m.asset_id = v.asset_id LEFT JOIN asset_env e ON e.asset_id = v.asset_id \
             LEFT JOIN env_elevation el ON el.id = e.elevation_id"
        );
        Scope { params: vec![("uid", uid.into()), ("stale", stale.into()), ("skeys", skeys.into())], with_: String::new(), base, where_ }
    }

    /// "{with_} ... {base} ... {where}" 자리를 채운다
    pub fn fill(&self, sql: &str) -> String {
        sql.replace("{with_}", &self.with_).replace("{base}", &self.base).replace("{where}", &self.where_)
    }
}
