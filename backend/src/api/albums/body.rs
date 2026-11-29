//! 앨범 요청 본문 읽기.
//! albums.rs 에서 옮겨 왔을 뿐 내용은 같다.
use super::*;

// ---------------------------------------------------------------- 요청 본문
// 모르는 필드는 예전처럼 무시한다. 오류 문구는 req::describe 가 예전 문구로 옮긴다.

/// 앨범 이름: 80자 이하, 비어 있으면 안 되고, 앞뒤 공백을 자른 뒤에도 비면 안 되며 제어문자가 없어야 한다.
pub(super) fn name_de<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let name = str_max::<D, 80>(d)?;
    if name.is_empty() {
        return Err(D::Error::custom("too short"));
    }
    let v = name.trim().to_string();
    if v.is_empty() || has_control(&v) {
        return Err(D::Error::custom("invalid name"));
    }
    Ok(v)
}

/// 고치기용: 없음·null 은 None, 빈 문자열은 "too short"
pub(super) fn opt_name_de<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    match opt_str_max::<D, 80>(d)? {
        Some(n) if n.is_empty() => Err(D::Error::custom("too short")),
        o => Ok(o),
    }
}

pub(super) fn account_de<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let a = str_max::<D, 64>(d)?;
    if a.is_empty() {
        return Err(D::Error::custom("too short"));
    }
    Ok(a)
}

pub(super) fn viewer() -> String {
    "viewer".to_string()
}

pub(super) fn types_de<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    let J::Array(a) = J::deserialize(d)? else { return Err(D::Error::custom("must be a list")) };
    if a.is_empty() || a.len() > 2 {
        return Err(D::Error::custom("invalid length"));
    }
    a.iter().map(|x| x.as_str().map(str::to_string).ok_or_else(|| D::Error::custom("must be strings"))).collect::<Result<Vec<_>, _>>().map(Some)
}

pub(super) fn dt_de<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
    let bad = || D::Error::custom("invalid datetime");
    match J::deserialize(d)? {
        J::Null => Ok(None),
        J::String(s) => parse_dt(&s).map(|x| Some(x.0)).ok_or_else(bad),
        J::Number(n) => n.as_f64().and_then(|f| parse_dt(&f.to_string())).map(|x| Some(x.0)).ok_or_else(bad),
        _ => Err(bad()),
    }
}

/// asset_ids: 1~200 개의 문자열. 올바른 UUID 만 (순서 유지, 중복 제거) 남긴다.
pub(super) fn ids_de<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Uuid>, D::Error> {
    let J::Array(a) = J::deserialize(d)? else { return Err(D::Error::custom("must be a list")) };
    if a.is_empty() || a.len() > MAX_BATCH {
        return Err(D::Error::custom("invalid length"));
    }
    let mut out: Vec<Uuid> = Vec::new();
    let mut seen = HashSet::new();
    for x in &a {
        let Some(s) = x.as_str() else { return Err(D::Error::custom("must be strings")) };
        if let Some(u) = parse_uuid_lenient(s) {
            if seen.insert(u) {
                out.push(u);
            }
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
pub(super) struct CreateAlbumReq {
    #[serde(deserialize_with = "name_de")]
    pub(super) name: String,
    #[serde(default, deserialize_with = "str_max::<_, 500>")]
    pub(super) description: String,
}

#[derive(Deserialize)]
pub(super) struct PatchAlbumReq {
    #[serde(default, deserialize_with = "opt_name_de")]
    pub(super) name: Option<String>,
    #[serde(default, deserialize_with = "opt_str_max::<_, 500>")]
    pub(super) description: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct IdsReq {
    #[serde(deserialize_with = "ids_de")]
    pub(super) asset_ids: Vec<Uuid>,
}

#[derive(Deserialize)]
pub(super) struct InviteReq {
    #[serde(deserialize_with = "account_de")]
    pub(super) account: String,
    #[serde(default = "viewer", deserialize_with = "str_max::<_, { usize::MAX }>")]
    pub(super) role: String,
}

#[derive(Deserialize)]
pub(super) struct RoleReq {
    #[serde(deserialize_with = "str_max::<_, { usize::MAX }>")]
    pub(super) role: String,
}

#[derive(Deserialize)]
pub(super) struct ScopeReq {
    #[serde(default, deserialize_with = "lenient_int")]
    pub(super) folder_id: Option<i64>,
    #[serde(default, deserialize_with = "lenient_bool")]
    pub(super) include_subfolders: Option<bool>,
    #[serde(default, deserialize_with = "types_de")]
    pub(super) media_types: Option<Vec<String>>,
    #[serde(default, deserialize_with = "dt_de")]
    pub(super) date_from: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "dt_de")]
    pub(super) date_to: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "lenient_bool")]
    pub(super) allow_motion: Option<bool>,
    #[serde(default, deserialize_with = "lenient_bool")]
    pub(super) share_gps: Option<bool>,
    #[serde(default, deserialize_with = "opt_str_max::<_, 200>")]
    pub(super) camera: Option<String>,
    #[serde(default, deserialize_with = "opt_str_max::<_, 100>")]
    pub(super) tag: Option<String>,
}

#[derive(serde::Deserialize)]
pub(super) struct CoverReq {
    /// 없으면(null) 대표 사진을 자동(가장 최근)으로 되돌린다
    #[serde(default)]
    pub(super) asset_id: Option<Uuid>,
}

#[derive(serde::Deserialize)]
pub(super) struct PinReq {
    pub(super) pinned: bool,
}

#[derive(Deserialize)]
pub(super) struct ApproveReq {
    #[serde(default, deserialize_with = "lenient_int")]
    pub(super) expected_total: Option<i64>,
}

pub(super) fn has_control(s: &str) -> bool {
    s.chars().any(|c| (c as u32) < 32)
}


/// 본문 검사: 예전 손코딩 검사를 그대로 옮겨 둔 기준과 새 구조체 읽기의 결과(값·오류 문구)가 같은지 본다.
/// 오류가 한 군데일 때는 완전히 같고, 둘 이상이면 본문에 나온 순서의 첫 오류가 나온다(req.rs 설명 참고).
#[cfg(test)]
mod body_tests {
    use super::*;

    fn body_of(body: &[u8]) -> ApiResult<Map<String, J>> {
        let v = parse_json_body(body)?;
        Ok(body_obj(&v)?.clone())
    }
    fn old_album_name(o: &Map<String, J>) -> ApiResult<String> {
        let name = b_str(o, "name", true, 80)?.unwrap_or_default();
        if name.is_empty() {
            return Err(ApiError::unprocessable("name: too short"));
        }
        let v = name.trim().to_string();
        if v.is_empty() || has_control(&v) {
            return Err(ApiError::unprocessable("name: invalid name"));
        }
        Ok(v)
    }
    fn old_create(b: &[u8]) -> ApiResult<(String, String)> {
        let o = body_of(b)?;
        let name = old_album_name(&o)?;
        let description = match o.get("description") {
            None => String::new(),
            Some(_) => b_str(&o, "description", true, 500)?.unwrap_or_default(),
        };
        Ok((name, description))
    }
    fn new_create(b: &[u8]) -> ApiResult<(String, String)> {
        let CreateAlbumReq { name, description } = parse_body(b)?;
        Ok((name, description))
    }
    fn old_patch(b: &[u8]) -> ApiResult<(Option<String>, Option<String>)> {
        let o = body_of(b)?;
        let name = b_str(&o, "name", false, 80)?;
        if matches!(&name, Some(n) if n.is_empty()) {
            return Err(ApiError::unprocessable("name: too short"));
        }
        Ok((name, b_str(&o, "description", false, 500)?))
    }
    fn new_patch(b: &[u8]) -> ApiResult<(Option<String>, Option<String>)> {
        let PatchAlbumReq { name, description } = parse_body(b)?;
        Ok((name, description))
    }
    fn old_ids(b: &[u8]) -> ApiResult<Vec<Uuid>> {
        let o = body_of(b)?;
        let Some(v) = o.get("asset_ids") else { return Err(ApiError::unprocessable("asset_ids: field required")) };
        let Some(a) = v.as_array() else { return Err(ApiError::unprocessable("asset_ids: must be a list")) };
        if a.is_empty() || a.len() > MAX_BATCH {
            return Err(ApiError::unprocessable("asset_ids: invalid length"));
        }
        let mut out: Vec<Uuid> = Vec::new();
        let mut seen = HashSet::new();
        for x in a {
            let Some(s) = x.as_str() else { return Err(ApiError::unprocessable("asset_ids: must be strings")) };
            if let Some(u) = parse_uuid_lenient(s) {
                if seen.insert(u) {
                    out.push(u);
                }
            }
        }
        Ok(out)
    }
    fn new_ids(b: &[u8]) -> ApiResult<Vec<Uuid>> {
        Ok(parse_body::<IdsReq>(b)?.asset_ids)
    }
    fn old_invite(b: &[u8]) -> ApiResult<(String, String)> {
        let o = body_of(b)?;
        let raw = b_str(&o, "account", true, 64)?.unwrap_or_default();
        if raw.is_empty() {
            return Err(ApiError::unprocessable("account: too short"));
        }
        let role = match o.get("role") {
            None => "viewer".to_string(),
            Some(_) => b_str(&o, "role", true, usize::MAX)?.unwrap_or_default(),
        };
        Ok((raw, role))
    }
    fn new_invite(b: &[u8]) -> ApiResult<(String, String)> {
        let InviteReq { account, role } = parse_body(b)?;
        Ok((account, role))
    }
    fn old_role(b: &[u8]) -> ApiResult<String> {
        let o = body_of(b)?;
        Ok(b_str(&o, "role", true, usize::MAX)?.unwrap_or_default())
    }
    fn new_role(b: &[u8]) -> ApiResult<String> {
        Ok(parse_body::<RoleReq>(b)?.role)
    }
    fn old_b_dt(o: &Map<String, J>, k: &str) -> ApiResult<Option<DateTime<Utc>>> {
        match o.get(k) {
            None | Some(J::Null) => Ok(None),
            Some(J::String(s)) => parse_dt(s).map(|x| Some(x.0)).ok_or_else(|| ApiError::unprocessable(&format!("{k}: invalid datetime"))),
            Some(J::Number(n)) => n.as_f64().and_then(|f| parse_dt(&f.to_string())).map(|x| Some(x.0)).ok_or_else(|| ApiError::unprocessable(&format!("{k}: invalid datetime"))),
            _ => Err(ApiError::unprocessable(&format!("{k}: invalid datetime"))),
        }
    }
    type Scope = (i64, bool, Vec<String>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, bool, bool);
    fn old_scope(b: &[u8]) -> ApiResult<Scope> {
        let o = body_of(b)?;
        let folder_id = b_int(&o, "folder_id")?.ok_or_else(|| ApiError::unprocessable("folder_id: field required"))?;
        if folder_id < 1 {
            return Err(ApiError::unprocessable("folder_id: out of range"));
        }
        let include = b_bool(&o, "include_subfolders")?.unwrap_or(false);
        let types_in: Vec<String> = match o.get("media_types") {
            None => vec!["image".into(), "video".into()],
            Some(J::Array(a)) => {
                if a.is_empty() || a.len() > 2 {
                    return Err(ApiError::unprocessable("media_types: invalid length"));
                }
                let mut v = Vec::new();
                for x in a {
                    v.push(x.as_str().ok_or_else(|| ApiError::unprocessable("media_types: must be strings"))?.to_string());
                }
                v
            }
            _ => return Err(ApiError::unprocessable("media_types: must be a list")),
        };
        let date_from = old_b_dt(&o, "date_from")?;
        let date_to = old_b_dt(&o, "date_to")?;
        let allow_motion = b_bool(&o, "allow_motion")?.unwrap_or(false);
        let share_gps = b_bool(&o, "share_gps")?.unwrap_or(false);
        Ok((folder_id, include, types_in, date_from, date_to, allow_motion, share_gps))
    }
    fn new_scope(b: &[u8]) -> ApiResult<Scope> {
        let ScopeReq { folder_id, include_subfolders, media_types, date_from, date_to, allow_motion, share_gps, .. } = parse_body(b)?;
        let folder_id = folder_id.ok_or_else(|| ApiError::unprocessable("folder_id: field required"))?;
        if folder_id < 1 {
            return Err(ApiError::unprocessable("folder_id: out of range"));
        }
        Ok((
            folder_id,
            include_subfolders.unwrap_or(false),
            media_types.unwrap_or_else(|| vec!["image".into(), "video".into()]),
            date_from,
            date_to,
            allow_motion.unwrap_or(false),
            share_gps.unwrap_or(false),
        ))
    }
    fn old_approve(b: &[u8]) -> ApiResult<i64> {
        let o = body_of(b)?;
        let e = b_int(&o, "expected_total")?.ok_or_else(|| ApiError::unprocessable("expected_total: field required"))?;
        Ok(e)
    }
    fn new_approve(b: &[u8]) -> ApiResult<i64> {
        parse_body::<ApproveReq>(b)?.expected_total.ok_or_else(|| ApiError::unprocessable("expected_total: field required"))
    }

    fn show<T: std::fmt::Debug>(r: ApiResult<T>) -> String {
        match r {
            Ok(v) => format!("ok {v:?}"),
            Err(e) => format!("{} {}", e.status.as_u16(), e.detail),
        }
    }
    fn same<T: std::fmt::Debug>(name: &str, old: fn(&[u8]) -> ApiResult<T>, new: fn(&[u8]) -> ApiResult<T>, bodies: &[String]) {
        for b in bodies {
            assert_eq!(show(old(b.as_bytes())), show(new(b.as_bytes())), "{name}: {b}");
        }
    }
    fn lst(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    const U1: &str = "11111111-1111-1111-1111-111111111111";
    const U2: &str = "{22222222-2222-2222-2222-222222222222}";

    #[test]
    fn album_name_and_description() {
        let long = "가".repeat(81);
        let longd = "x".repeat(501);
        let mut v = lst(&[
            "{}", "[]", "{", "null", r#"{"name":"a"}"#, r#"{"name":""}"#, r#"{"name":"  "}"#, r#"{"name":" a b "}"#, r#"{"name":"a\u0001"}"#, r#"{"name":"a\nb"}"#,
            r#"{"name":null}"#, r#"{"name":3}"#, r#"{"name":["a"]}"#, r#"{"name":"a","description":null}"#, r#"{"name":"a","description":"d"}"#,
            r#"{"name":"a","description":3}"#, r#"{"name":"a","extra":1}"#, r#"{"description":"d"}"#, r#"{"name":"가나다"}"#,
        ]);
        v.push(format!(r#"{{"name":"{long}"}}"#));
        v.push(format!(r#"{{"name":"{}"}}"#, "가".repeat(80)));
        v.push(format!(r#"{{"name":"a","description":"{longd}"}}"#));
        same("create", old_create, new_create, &v);
        same("patch", old_patch, new_patch, &v);
    }

    #[test]
    fn asset_ids() {
        let many: Vec<String> = (0..201).map(|_| format!("\"{U1}\"")).collect();
        let ok200: Vec<String> = (0..200).map(|_| format!("\"{U1}\"")).collect();
        let v = vec![
            "{}".to_string(), "[]".to_string(), r#"{"asset_ids":null}"#.to_string(), r#"{"asset_ids":"x"}"#.to_string(), r#"{"asset_ids":[]}"#.to_string(),
            format!(r#"{{"asset_ids":["{U1}","{U2}","{U1}"]}}"#), format!(r#"{{"asset_ids":["{U1}",3]}}"#), r#"{"asset_ids":["nope"]}"#.to_string(),
            format!(r#"{{"asset_ids":[{}]}}"#, many.join(",")), format!(r#"{{"asset_ids":[{}]}}"#, ok200.join(",")),
            format!(r#"{{"asset_ids":["urn:uuid:{U1}", " {U1} "]}}"#),
        ];
        same("ids", old_ids, new_ids, &v);
    }

    #[test]
    fn members() {
        let v = lst(&[
            "{}", "[]", r#"{"account":"a"}"#, r#"{"account":""}"#, r#"{"account":null}"#, r#"{"account":5}"#, r#"{"account":"a","role":"editor"}"#,
            r#"{"account":"a","role":null}"#, r#"{"account":"a","role":3}"#, r#"{"role":"editor"}"#, r#"{"account":"A B","role":"x"}"#,
            &format!(r#"{{"account":"{}"}}"#, "a".repeat(65)), &format!(r#"{{"account":"{}"}}"#, "a".repeat(64)), r#"{"role":null}"#, r#"{"role":"viewer","x":1}"#,
        ]);
        // 오류가 둘인 본문(account 없음 + role 이 null)은 첫 오류가 본문 순서를 따르므로 제외한다 (req.rs 설명 참고)
        let one_fault: Vec<String> = v.iter().filter(|b| b.as_str() != r#"{"role":null}"#).cloned().collect();
        same("invite", old_invite, new_invite, &one_fault);
        same("role", old_role, new_role, &v);
    }

    #[test]
    fn scope_and_approve() {
        let v = lst(&[
            "{}", "[]", r#"{"folder_id":1}"#, r#"{"folder_id":"2"}"#, r#"{"folder_id":2.0}"#, r#"{"folder_id":2.5}"#, r#"{"folder_id":0}"#, r#"{"folder_id":null}"#,
            r#"{"folder_id":"x"}"#, r#"{"folder_id":true}"#, r#"{"folder_id":1,"include_subfolders":"yes","allow_motion":1,"share_gps":"off"}"#,
            r#"{"folder_id":1,"include_subfolders":"maybe"}"#, r#"{"folder_id":1,"include_subfolders":2}"#, r#"{"folder_id":1,"include_subfolders":null}"#,
            r#"{"folder_id":1,"media_types":["image"]}"#, r#"{"folder_id":1,"media_types":["video","image"]}"#, r#"{"folder_id":1,"media_types":[]}"#,
            r#"{"folder_id":1,"media_types":["a","b","c"]}"#, r#"{"folder_id":1,"media_types":[1]}"#, r#"{"folder_id":1,"media_types":null}"#,
            r#"{"folder_id":1,"media_types":"image"}"#, r#"{"folder_id":1,"media_types":["bogus"]}"#,
            r#"{"folder_id":1,"date_from":"2024-01-01","date_to":"2024-02-01T10:00:00Z"}"#, r#"{"folder_id":1,"date_from":"2024-01-01T00:00:00+09:00"}"#,
            r#"{"folder_id":1,"date_from":"zzz"}"#, r#"{"folder_id":1,"date_from":1700000000}"#, r#"{"folder_id":1,"date_from":1700000000.5}"#,
            r#"{"folder_id":1,"date_from":true}"#, r#"{"folder_id":1,"date_to":[1]}"#, r#"{"folder_id":1,"date_from":null,"date_to":null}"#,
            r#"{"folder_id":1,"date_from":""}"#,
            r#"{"expected_total":0}"#, r#"{"expected_total":5}"#, r#"{"expected_total":"7"}"#, r#"{"expected_total":-1}"#, r#"{"expected_total":null}"#,
            r#"{"expected_total":"x"}"#, r#"{"expected_total":1.5}"#,
        ]);
        same("scope", old_scope, new_scope, &v);
        same("approve", old_approve, new_approve, &v);
    }
}
