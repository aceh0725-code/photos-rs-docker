//! 요청 본문을 serde 구조체로 읽는 공통 경로.
//!
//! 구조체에 `#[serde(deny_unknown_fields)]` 를 붙이고 `parse_body::<T>(&body)` 로 읽는다.
//! 오류는 예전 손코딩 검사(`web::b_str` 등)와 같은 422 JSON 으로 바꿔 준다:
//! `[{"type":"value_error","loc":[],"msg":"<필드>: <사유>"}]`.
//! 한 요청에 오류가 둘 이상이면 serde 는 본문에 나온 순서대로 첫 오류를 돌려준다
//! (예전에는 선언한 순서였다). 오류가 하나일 때의 응답은 완전히 같다.
use serde::de::{DeserializeOwned, Deserializer, Error as _};
use serde::Deserialize;

use crate::web::{body_obj, parse_json_body, ApiError, ApiResult};

/// 본문(JSON 객체)을 `T` 로 읽는다. 객체가 아니거나 JSON 이 깨졌으면 예전과 같은 422.
pub fn parse_body<T: DeserializeOwned>(bytes: &[u8]) -> ApiResult<T> {
    let v = parse_json_body(bytes)?;
    body_obj(&v)?;
    serde_path_to_error::deserialize(&v).map_err(|e| {
        let path = e.path().to_string();
        let msg = e.inner().to_string();
        ApiError::unprocessable(&describe(&path, &msg))
    })
}

/// serde 오류 문구를 예전 문구로 옮긴다.
fn describe(path: &str, msg: &str) -> String {
    let name = |s: &str, pre: &str| -> Option<String> {
        let r = s.strip_prefix(pre)?;
        Some(r.split('`').next().unwrap_or("").to_string())
    };
    if let Some(k) = name(msg, "unknown field `") {
        return format!("{k}: extra fields not permitted");
    }
    if let Some(k) = name(msg, "missing field `") {
        return format!("{k}: field required");
    }
    let key = if path == "." { "body" } else { path };
    // `custom` 오류: "too long" 처럼 사유만 들어 있다
    if matches!(msg, "too long" | "too short" | "invalid name" | "invalid length" | "invalid datetime" | "too many items" | "must be strings" | "must be a list" | "must be an integer" | "must be a number" | "must be a boolean") {
        return format!("{key}: {msg}");
    }
    let want = msg.rsplit("expected ").next().unwrap_or("");
    let kind = if want.starts_with("a string") {
        "a string"
    } else if want.starts_with("a boolean") {
        "a boolean"
    } else if want.contains("floating") || want.starts_with("f64") {
        "a number"
    } else if want.contains("integer") || want.starts_with("i64") || want.starts_with("u64") {
        "an integer"
    } else {
        return format!("{key}: invalid value");
    };
    format!("{key}: must be {kind}")
}

/// 문자 수 `N` 이하 문자열 (b_str 의 max_len 과 같은 셈법)
pub fn str_max<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    if s.chars().count() > N {
        return Err(D::Error::custom("too long"));
    }
    Ok(s)
}

/// 없어도, null 이어도 되는 문자 수 `N` 이하 문자열. `#[serde(default)]` 와 함께 쓴다.
pub fn opt_str_max<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<Option<String>, D::Error> {
    match Option::<String>::deserialize(d)? {
        Some(s) if s.chars().count() > N => Err(D::Error::custom("too long")),
        o => Ok(o),
    }
}

fn lenient(v: serde_json::Value, what: &str) -> Option<serde_json::Value> {
    let _ = what;
    if v.is_null() {
        None
    } else {
        Some(v)
    }
}

/// `b_int`: 정수, 소수점 없는 실수, 숫자 문자열을 받고 null·없음은 None
pub fn lenient_int<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    use serde_json::Value as J;
    let Some(v) = lenient(J::deserialize(d)?, "int") else { return Ok(None) };
    match &v {
        J::Number(n) if n.is_i64() => Ok(n.as_i64()),
        J::Number(n) if n.as_f64().map(|f| f.fract() == 0.0).unwrap_or(false) => Ok(n.as_f64().map(|f| f as i64)),
        J::String(s) => s.trim().parse().map(Some).map_err(|_| D::Error::custom("must be an integer")),
        _ => Err(D::Error::custom("must be an integer")),
    }
}

/// 값이 들어왔는지(null 포함)도 알아야 할 때: 없으면 None, 있으면 Some(값)
pub fn lenient_int_p<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    lenient_int(d).map(Some)
}
pub fn opt_str_max_p<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<Option<Option<String>>, D::Error> {
    opt_str_max::<D, N>(d).map(Some)
}

/// `b_bool`: true/false, 0/1, "true"·"yes"·"on" 같은 문자열
pub fn lenient_bool<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    use serde_json::Value as J;
    let Some(v) = lenient(J::deserialize(d)?, "bool") else { return Ok(None) };
    match &v {
        J::Bool(b) => Ok(Some(*b)),
        J::Number(n) if n.as_i64() == Some(0) || n.as_i64() == Some(1) => Ok(Some(n.as_i64() == Some(1))),
        J::String(s) => match s.to_lowercase().as_str() {
            "true" | "1" | "yes" | "on" | "t" | "y" => Ok(Some(true)),
            "false" | "0" | "no" | "off" | "f" | "n" => Ok(Some(false)),
            _ => Err(D::Error::custom("must be a boolean")),
        },
        _ => Err(D::Error::custom("must be a boolean")),
    }
}

/// 문자열 목록 (항목 수 `N` 이하). 없음·null 은 None
pub fn str_list_max<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    use serde_json::Value as J;
    match J::deserialize(d)? {
        J::Null => Ok(None),
        J::Array(a) => {
            if a.len() > N {
                return Err(D::Error::custom("too many items"));
            }
            a.iter().map(|x| x.as_str().map(str::to_string).ok_or_else(|| D::Error::custom("must be strings"))).collect::<Result<Vec<_>, _>>().map(Some)
        }
        _ => Err(D::Error::custom("must be a list")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::{b_str, body_obj, forbid_extra, parse_json_body};
    use crate::api::auth_routes::{DeviceReq, LoginReq};
    use serde_json::Value as J;

    /// 예전 login 본문 검사 (그대로 옮겨 둔 기준)
    fn old_login(body: &[u8]) -> ApiResult<(String, String, Option<String>)> {
        let v = parse_json_body(body)?;
        let o = body_obj(&v)?;
        forbid_extra(o, &["account", "password", "otp"])?;
        let account = b_str(o, "account", true, 128)?.unwrap_or_default();
        let password = b_str(o, "password", true, 1024)?.unwrap_or_default();
        let otp = b_str(o, "otp", false, 16)?;
        Ok((account, password, otp))
    }
    /// 예전 set_device 본문 검사
    fn old_device(body: &[u8]) -> ApiResult<(Option<String>, Option<String>, Option<String>)> {
        let v = parse_json_body(body)?;
        let o = body_obj(&v)?;
        forbid_extra(o, &["model", "id", "name"])?;
        Ok((b_str(o, "model", false, 64)?, b_str(o, "id", false, 16)?, b_str(o, "name", false, 200)?))
    }

    fn detail(e: ApiError) -> String {
        format!("{} {}", e.status.as_u16(), e.detail)
    }

    #[test]
    fn login_errors_match_old() {
        let long = "x".repeat(129);
        let cases: Vec<String> = vec![
            r#"{"account":"a","password":"b"}"#.into(),
            r#"{"account":"a","password":"b","otp":"123 456"}"#.into(),
            r#"{"account":"a","password":"b","otp":null}"#.into(),
            r#"{"password":"b"}"#.into(),
            r#"{"account":"a"}"#.into(),
            r#"{"account":1,"password":"b"}"#.into(),
            r#"{"account":null,"password":"b"}"#.into(),
            r#"{"account":"a","password":true}"#.into(),
            r#"{"account":"a","password":"b","otp":5}"#.into(),
            r#"{"account":"a","password":"b","extra":1}"#.into(),
            r#"{"account":"a","extra":1}"#.into(),
            format!(r#"{{"account":"{long}","password":"b"}}"#),
            format!(r#"{{"account":"a","password":"b","otp":"{}"}}"#, "9".repeat(17)),
            r#"{"account":"가나다","password":"b"}"#.into(),
            r#"[1]"#.into(),
            r#""s""#.into(),
            r#"null"#.into(),
            r#"{"#.into(),
            "".into(),
        ];
        for c in &cases {
            let old = old_login(c.as_bytes());
            let new = parse_body::<LoginReq>(c.as_bytes());
            match (old, new) {
                (Ok(o), Ok(n)) => assert_eq!((o.0, o.1, o.2), (n.account, n.password, n.otp), "{c}"),
                (Err(o), Err(n)) => assert_eq!(detail(o), detail(n), "{c}"),
                (o, n) => panic!("{c}: old ok={} new ok={}", o.is_ok(), n.is_ok()),
            }
        }
    }

    #[test]
    fn device_errors_match_old() {
        let cases: Vec<String> = vec![
            r#"{}"#.into(),
            r#"{"model":"iPhone","id":"0123456789abcdef","name":"내 폰"}"#.into(),
            r#"{"model":null,"id":null,"name":null}"#.into(),
            r#"{"model":3}"#.into(),
            r#"{"id":[1]}"#.into(),
            r#"{"name":{"a":1}}"#.into(),
            r#"{"zzz":1}"#.into(),
            format!(r#"{{"model":"{}"}}"#, "m".repeat(65)),
            format!(r#"{{"name":"{}"}}"#, "n".repeat(201)),
            format!(r#"{{"id":"{}"}}"#, "0".repeat(17)),
            r#"[]"#.into(),
        ];
        for c in &cases {
            let old = old_device(c.as_bytes());
            let new = parse_body::<DeviceReq>(c.as_bytes());
            match (old, new) {
                (Ok(o), Ok(n)) => assert_eq!(o, (n.model, n.id, n.name), "{c}"),
                (Err(o), Err(n)) => assert_eq!(detail(o), detail(n), "{c}"),
                (o, n) => panic!("{c}: old ok={} new ok={}", o.is_ok(), n.is_ok()),
            }
        }
    }

    #[test]
    fn error_shape() {
        let e = parse_body::<LoginReq>(br#"{"password":"b"}"#).unwrap_err();
        assert_eq!(e.status.as_u16(), 422);
        let want: J = serde_json::json!([{"type": "value_error", "loc": [], "msg": "account: field required"}]);
        assert_eq!(e.detail, want);
    }
}
