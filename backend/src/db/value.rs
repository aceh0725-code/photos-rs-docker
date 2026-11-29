//! 쿼리 매개변수(`Arg`)와 결과 값(`Val`, `RowExt`). db.rs 에서 옮겨 왔을 뿐 내용은 같다.
use super::*;

// ---------------------------------------------------------------- 매개변수

#[derive(Clone, Debug)]
pub enum Arg {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Uuid(Uuid),
    Ts(DateTime<Utc>),
    Date(NaiveDate),
    Json(serde_json::Value),
    Bytes(Vec<u8>),
    Arr(Vec<Arg>),
}

fn unspecified() -> Type {
    Type::new("unspecified".into(), 0, Kind::Pseudo, "pg_catalog".into())
}

impl Arg {
    /// prepare 에 보낼 매개변수 형식. psycopg 처럼 정수는 값이 들어가는 가장 작은 정수형으로 보낸다.
    pub(super) fn declared_type(&self) -> Type {
        match self {
            Arg::Null | Arg::Str(_) => unspecified(),
            Arg::Bool(_) => Type::BOOL,
            Arg::Int(i) => {
                if *i >= i16::MIN as i64 && *i <= i16::MAX as i64 {
                    Type::INT2
                } else if *i >= i32::MIN as i64 && *i <= i32::MAX as i64 {
                    Type::INT4
                } else {
                    Type::INT8
                }
            }
            Arg::Float(_) => Type::FLOAT8,
            Arg::Uuid(_) => Type::UUID,
            Arg::Ts(_) => Type::TIMESTAMPTZ,
            Arg::Date(_) => Type::DATE,
            Arg::Json(_) => Type::JSONB,
            Arg::Bytes(_) => Type::BYTEA,
            Arg::Arr(items) => {
                let first = items.iter().find(|a| !matches!(a, Arg::Null));
                match first {
                    Some(Arg::Int(_)) => Type::INT8_ARRAY,
                    Some(Arg::Float(_)) => Type::FLOAT8_ARRAY,
                    Some(Arg::Uuid(_)) => Type::UUID_ARRAY,
                    Some(Arg::Bool(_)) => Type::BOOL_ARRAY,
                    Some(Arg::Ts(_)) => Type::TIMESTAMPTZ_ARRAY,
                    Some(Arg::Str(_)) => Type::TEXT_ARRAY,
                    _ => unspecified(),
                }
            }
        }
    }
}

fn base_type(ty: &Type) -> Type {
    match ty.kind() {
        Kind::Domain(inner) => base_type(inner),
        _ => ty.clone(),
    }
}

fn is_textish(ty: &Type) -> bool {
    matches!(*ty, Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN)
        || ty.name() == "citext"
        || matches!(ty.kind(), Kind::Enum(_))
}

fn put_str(s: &str, out: &mut BytesMut) {
    out.put_slice(s.as_bytes());
}

/// 10진 문자열 -> numeric 이진 형식
pub(super) fn encode_numeric(s: &str, out: &mut BytesMut) -> Result<(), BoxErr> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("nan") {
        out.put_i16(0);
        out.put_i16(0);
        out.put_u16(0xC000);
        out.put_u16(0);
        return Ok(());
    }
    let (neg, body) = if let Some(r) = s.strip_prefix('-') { (true, r) } else { (false, s.strip_prefix('+').unwrap_or(s)) };
    // 지수 표기는 f64 로 풀어 다시 쓴다
    let body_owned;
    let body = if body.contains(['e', 'E']) {
        let v: f64 = body.parse()?;
        body_owned = format!("{v:.15}");
        body_owned.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        body.to_string()
    };
    let (ip, fp) = match body.split_once('.') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (body.clone(), String::new()),
    };
    if !ip.chars().all(|c| c.is_ascii_digit()) || !fp.chars().all(|c| c.is_ascii_digit()) {
        return Err("invalid numeric".into());
    }
    let dscale = fp.len() as u16;
    let ip = ip.trim_start_matches('0');
    // 정수부를 앞에서 4자리 단위로 맞춘다
    let pad_i = (4 - ip.len() % 4) % 4;
    let ipad = format!("{}{}", "0".repeat(pad_i), ip);
    let pad_f = (4 - fp.len() % 4) % 4;
    let fpad = format!("{}{}", fp, "0".repeat(pad_f));
    let mut digits: Vec<i16> = Vec::new();
    for ch in ipad.as_bytes().chunks(4) {
        digits.push(std::str::from_utf8(ch)?.parse()?);
    }
    let int_groups = digits.len() as i16;
    for ch in fpad.as_bytes().chunks(4) {
        digits.push(std::str::from_utf8(ch)?.parse()?);
    }
    let mut weight = int_groups - 1;
    // 앞의 0 묶음 제거
    while !digits.is_empty() && digits[0] == 0 {
        digits.remove(0);
        weight -= 1;
    }
    while !digits.is_empty() && *digits.last().unwrap() == 0 {
        digits.pop();
    }
    if digits.is_empty() {
        weight = 0;
    }
    out.put_i16(digits.len() as i16);
    out.put_i16(weight);
    out.put_u16(if neg && !digits.is_empty() { 0x4000 } else { 0 });
    out.put_u16(dscale);
    for d in digits {
        out.put_i16(d);
    }
    Ok(())
}

pub(super) fn decode_numeric(raw: &[u8]) -> Result<String, BoxErr> {
    if raw.len() < 8 {
        return Err("bad numeric".into());
    }
    let nd = i16::from_be_bytes([raw[0], raw[1]]) as usize;
    let weight = i16::from_be_bytes([raw[2], raw[3]]) as i32;
    let sign = u16::from_be_bytes([raw[4], raw[5]]);
    let dscale = u16::from_be_bytes([raw[6], raw[7]]) as usize;
    if sign == 0xC000 {
        return Ok("NaN".into());
    }
    let mut digits = Vec::with_capacity(nd);
    for i in 0..nd {
        let o = 8 + i * 2;
        digits.push(i16::from_be_bytes([raw[o], raw[o + 1]]) as i32);
    }
    let mut int_part = String::new();
    for i in 0..=weight.max(-1) {
        let d = digits.get(i as usize).copied().unwrap_or(0);
        if int_part.is_empty() {
            int_part = d.to_string();
        } else {
            int_part.push_str(&format!("{d:04}"));
        }
    }
    if int_part.is_empty() {
        int_part = "0".into();
    }
    let mut frac = String::new();
    let mut idx = weight + 1;
    while frac.len() < dscale {
        let d = if idx < 0 { 0 } else { digits.get(idx as usize).copied().unwrap_or(0) };
        frac.push_str(&format!("{d:04}"));
        idx += 1;
    }
    frac.truncate(dscale);
    let mut s = String::new();
    if sign == 0x4000 {
        s.push('-');
    }
    s.push_str(&int_part);
    if dscale > 0 {
        s.push('.');
        s.push_str(&frac);
    }
    Ok(s)
}

fn ts_from_str(s: &str) -> Result<DateTime<Utc>, BoxErr> {
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Ok(t.with_timezone(&Utc));
    }
    if let Ok(t) = DateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f%#z") {
        return Ok(t.with_timezone(&Utc));
    }
    if let Ok(t) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        return Ok(t.and_utc());
    }
    if let Ok(t) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f") {
        return Ok(t.and_utc());
    }
    Err(format!("invalid timestamp {s:?}").into())
}

impl ToSql for Arg {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, BoxErr> {
        let ty = base_type(ty);
        if let Kind::Array(member) = ty.kind() {
            let items: Vec<Arg> = match self {
                Arg::Null => return Ok(IsNull::Yes),
                Arg::Arr(v) => v.clone(),
                Arg::Str(s) if s == "{}" => vec![],
                _ => return Err(format!("cannot send {self:?} as {ty}").into()),
            };
            let member = member.clone();
            postgres_protocol::types::array_to_sql(
                Some(postgres_protocol::types::ArrayDimension { len: items.len() as i32, lower_bound: 1 }),
                member.oid(),
                items.iter(),
                |e, w| match e.to_sql(&member, w)? {
                    IsNull::No => Ok(postgres_protocol::IsNull::No),
                    IsNull::Yes => Ok(postgres_protocol::IsNull::Yes),
                },
                out,
            )?;
            return Ok(IsNull::No);
        }
        match self {
            Arg::Null => return Ok(IsNull::Yes),
            Arg::Bool(b) => match ty {
                Type::BOOL => b.to_sql(&ty, out)?,
                Type::INT2 | Type::INT4 | Type::INT8 => return Arg::Int(*b as i64).to_sql(&ty, out),
                _ if is_textish(&ty) => {
                    put_str(if *b { "true" } else { "false" }, out);
                    IsNull::No
                }
                _ => return Err(format!("cannot send bool as {ty}").into()),
            },
            Arg::Int(i) => match ty {
                Type::INT2 => (i16::try_from(*i)?).to_sql(&ty, out)?,
                Type::INT4 => (i32::try_from(*i)?).to_sql(&ty, out)?,
                Type::INT8 => i.to_sql(&ty, out)?,
                Type::OID => (u32::try_from(*i)?).to_sql(&ty, out)?,
                Type::FLOAT4 => (*i as f32).to_sql(&ty, out)?,
                Type::FLOAT8 => (*i as f64).to_sql(&ty, out)?,
                Type::NUMERIC => {
                    encode_numeric(&i.to_string(), out)?;
                    IsNull::No
                }
                Type::BOOL => (*i != 0).to_sql(&ty, out)?,
                _ if is_textish(&ty) => {
                    put_str(&i.to_string(), out);
                    IsNull::No
                }
                _ => return Err(format!("cannot send int as {ty}").into()),
            },
            Arg::Float(f) => match ty {
                Type::FLOAT8 => f.to_sql(&ty, out)?,
                Type::FLOAT4 => (*f as f32).to_sql(&ty, out)?,
                Type::NUMERIC => {
                    encode_numeric(&format!("{f}"), out)?;
                    IsNull::No
                }
                Type::INT2 | Type::INT4 | Type::INT8 => return Arg::Int(f.round() as i64).to_sql(&ty, out),
                _ if is_textish(&ty) => {
                    put_str(&crate::util::py_float(*f), out);
                    IsNull::No
                }
                _ => return Err(format!("cannot send float as {ty}").into()),
            },
            Arg::Str(s) => match ty {
                Type::UUID => Uuid::parse_str(s)?.to_sql(&ty, out)?,
                Type::INT2 | Type::INT4 | Type::INT8 | Type::OID => return Arg::Int(s.trim().parse()?).to_sql(&ty, out),
                Type::FLOAT4 | Type::FLOAT8 => return Arg::Float(s.trim().parse()?).to_sql(&ty, out),
                Type::NUMERIC => {
                    encode_numeric(s, out)?;
                    IsNull::No
                }
                Type::BOOL => {
                    let v = matches!(s.trim().to_ascii_lowercase().as_str(), "t" | "true" | "1" | "yes" | "on" | "y");
                    v.to_sql(&ty, out)?
                }
                Type::JSON => {
                    put_str(s, out);
                    IsNull::No
                }
                Type::JSONB => {
                    out.put_u8(1);
                    put_str(s, out);
                    IsNull::No
                }
                Type::TIMESTAMPTZ => ts_from_str(s)?.to_sql(&ty, out)?,
                Type::TIMESTAMP => ts_from_str(s)?.naive_utc().to_sql(&ty, out)?,
                Type::DATE => NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")?.to_sql(&ty, out)?,
                Type::INET | Type::CIDR => {
                    let ip: std::net::IpAddr = s.trim().parse()?;
                    ip.to_sql(&Type::INET, out)?
                }
                Type::BYTEA => {
                    out.put_slice(s.as_bytes());
                    IsNull::No
                }
                _ => {
                    // text 계열·enum·알 수 없는 형식: 문자열 그대로
                    put_str(s, out);
                    IsNull::No
                }
            },
            Arg::Uuid(u) => match ty {
                Type::UUID => u.to_sql(&ty, out)?,
                _ if is_textish(&ty) => {
                    put_str(&u.to_string(), out);
                    IsNull::No
                }
                _ => return Err(format!("cannot send uuid as {ty}").into()),
            },
            Arg::Ts(t) => match ty {
                Type::TIMESTAMPTZ => t.to_sql(&ty, out)?,
                Type::TIMESTAMP => t.naive_utc().to_sql(&ty, out)?,
                Type::DATE => t.date_naive().to_sql(&ty, out)?,
                _ if is_textish(&ty) => {
                    put_str(&crate::util::py_isoformat(t), out);
                    IsNull::No
                }
                _ => return Err(format!("cannot send timestamp as {ty}").into()),
            },
            Arg::Date(d) => match ty {
                Type::DATE => d.to_sql(&ty, out)?,
                Type::TIMESTAMPTZ => d.and_hms_opt(0, 0, 0).unwrap().and_utc().to_sql(&ty, out)?,
                Type::TIMESTAMP => d.and_hms_opt(0, 0, 0).unwrap().to_sql(&ty, out)?,
                _ if is_textish(&ty) => {
                    put_str(&d.format("%Y-%m-%d").to_string(), out);
                    IsNull::No
                }
                _ => return Err(format!("cannot send date as {ty}").into()),
            },
            Arg::Json(v) => match ty {
                Type::JSONB => {
                    out.put_u8(1);
                    put_str(&serde_json::to_string(v)?, out);
                    IsNull::No
                }
                _ => {
                    put_str(&serde_json::to_string(v)?, out);
                    IsNull::No
                }
            },
            Arg::Bytes(b) => match ty {
                Type::BYTEA => {
                    out.put_slice(b);
                    IsNull::No
                }
                _ => return Err(format!("cannot send bytes as {ty}").into()),
            },
            Arg::Arr(_) => {
                if is_textish(&ty) {
                    return Err("array sent as text".into());
                }
                return Err(format!("cannot send array as {ty}").into());
            }
        };
        Ok(IsNull::No)
    }

    fn accepts(_: &Type) -> bool {
        true
    }

    postgres_types::to_sql_checked!();
}

// From 변환
impl From<()> for Arg {
    fn from(_: ()) -> Self {
        Arg::Null
    }
}
impl From<bool> for Arg {
    fn from(v: bool) -> Self {
        Arg::Bool(v)
    }
}
macro_rules! from_int {
    ($($t:ty),*) => {$(impl From<$t> for Arg { fn from(v: $t) -> Self { Arg::Int(v as i64) } })*};
}
from_int!(i16, i32, i64, u8, u16, u32, usize);
impl From<u64> for Arg {
    fn from(v: u64) -> Self {
        Arg::Int(v as i64)
    }
}
impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Arg::Float(v)
    }
}
impl From<f32> for Arg {
    fn from(v: f32) -> Self {
        Arg::Float(v as f64)
    }
}
impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Arg::Str(v.to_string())
    }
}
impl From<String> for Arg {
    fn from(v: String) -> Self {
        Arg::Str(v)
    }
}
impl From<&String> for Arg {
    fn from(v: &String) -> Self {
        Arg::Str(v.clone())
    }
}
impl From<Uuid> for Arg {
    fn from(v: Uuid) -> Self {
        Arg::Uuid(v)
    }
}
impl From<&Uuid> for Arg {
    fn from(v: &Uuid) -> Self {
        Arg::Uuid(*v)
    }
}
impl From<DateTime<Utc>> for Arg {
    fn from(v: DateTime<Utc>) -> Self {
        Arg::Ts(v)
    }
}
impl From<NaiveDate> for Arg {
    fn from(v: NaiveDate) -> Self {
        Arg::Date(v)
    }
}
impl From<serde_json::Value> for Arg {
    fn from(v: serde_json::Value) -> Self {
        Arg::Json(v)
    }
}
impl From<Vec<u8>> for Arg {
    fn from(v: Vec<u8>) -> Self {
        Arg::Bytes(v)
    }
}
impl From<&[u8]> for Arg {
    fn from(v: &[u8]) -> Self {
        Arg::Bytes(v.to_vec())
    }
}
impl<T: Into<Arg>> From<Option<T>> for Arg {
    fn from(v: Option<T>) -> Self {
        match v {
            Some(x) => x.into(),
            None => Arg::Null,
        }
    }
}
impl From<Vec<String>> for Arg {
    fn from(v: Vec<String>) -> Self {
        Arg::Arr(v.into_iter().map(Arg::Str).collect())
    }
}
impl From<&Vec<String>> for Arg {
    fn from(v: &Vec<String>) -> Self {
        Arg::Arr(v.iter().cloned().map(Arg::Str).collect())
    }
}
impl From<&[String]> for Arg {
    fn from(v: &[String]) -> Self {
        Arg::Arr(v.iter().cloned().map(Arg::Str).collect())
    }
}
impl From<Vec<&str>> for Arg {
    fn from(v: Vec<&str>) -> Self {
        Arg::Arr(v.into_iter().map(|s| Arg::Str(s.to_string())).collect())
    }
}
impl From<Vec<i64>> for Arg {
    fn from(v: Vec<i64>) -> Self {
        Arg::Arr(v.into_iter().map(Arg::Int).collect())
    }
}
impl From<&Vec<i64>> for Arg {
    fn from(v: &Vec<i64>) -> Self {
        Arg::Arr(v.iter().copied().map(Arg::Int).collect())
    }
}
impl From<Vec<i32>> for Arg {
    fn from(v: Vec<i32>) -> Self {
        Arg::Arr(v.into_iter().map(|x| Arg::Int(x as i64)).collect())
    }
}
impl From<Vec<f64>> for Arg {
    fn from(v: Vec<f64>) -> Self {
        Arg::Arr(v.into_iter().map(Arg::Float).collect())
    }
}
impl From<Vec<Uuid>> for Arg {
    fn from(v: Vec<Uuid>) -> Self {
        Arg::Arr(v.into_iter().map(Arg::Uuid).collect())
    }
}
impl From<&Vec<Uuid>> for Arg {
    fn from(v: &Vec<Uuid>) -> Self {
        Arg::Arr(v.iter().copied().map(Arg::Uuid).collect())
    }
}
impl From<&[Uuid]> for Arg {
    fn from(v: &[Uuid]) -> Self {
        Arg::Arr(v.iter().copied().map(Arg::Uuid).collect())
    }
}
impl From<Vec<Arg>> for Arg {
    fn from(v: Vec<Arg>) -> Self {
        Arg::Arr(v)
    }
}
impl From<&Arg> for Arg {
    fn from(v: &Arg) -> Self {
        v.clone()
    }
}

#[macro_export]
macro_rules! args {
    () => { Vec::<$crate::db::Arg>::new() };
    ($($x:expr),+ $(,)?) => { vec![$($crate::db::Arg::from($x)),+] };
}

// ---------------------------------------------------------------- 결과 값

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Numeric(String),
    Str(String),
    Uuid(Uuid),
    Ts(DateTime<Utc>),
    Date(NaiveDate),
    Json(serde_json::Value),
    Bytes(Vec<u8>),
    Arr(Vec<Val>),
}

impl<'a> FromSql<'a> for Val {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        let ty = base_type(ty);
        if let Kind::Array(member) = ty.kind() {
            let arr = postgres_protocol::types::array_from_sql(raw)?;
            let mut out = Vec::new();
            let mut it = arr.values();
            use fallible_iterator::FallibleIterator;
            while let Some(v) = it.next()? {
                out.push(match v {
                    None => Val::Null,
                    Some(b) => Val::from_sql(member, b)?,
                });
            }
            return Ok(Val::Arr(out));
        }
        Ok(match ty {
            Type::BOOL => Val::Bool(bool::from_sql(&ty, raw)?),
            Type::INT2 => Val::Int(i16::from_sql(&ty, raw)? as i64),
            Type::INT4 => Val::Int(i32::from_sql(&ty, raw)? as i64),
            Type::INT8 => Val::Int(i64::from_sql(&ty, raw)?),
            Type::OID => Val::Int(u32::from_sql(&ty, raw)? as i64),
            Type::FLOAT4 => Val::Float(f32::from_sql(&ty, raw)? as f64),
            Type::FLOAT8 => Val::Float(f64::from_sql(&ty, raw)?),
            Type::NUMERIC => Val::Numeric(decode_numeric(raw)?),
            Type::UUID => Val::Uuid(Uuid::from_sql(&ty, raw)?),
            Type::TIMESTAMPTZ => Val::Ts(DateTime::<Utc>::from_sql(&ty, raw)?),
            Type::TIMESTAMP => Val::Ts(NaiveDateTime::from_sql(&ty, raw)?.and_utc()),
            Type::DATE => Val::Date(NaiveDate::from_sql(&ty, raw)?),
            Type::JSON | Type::JSONB => Val::Json(serde_json::Value::from_sql(&ty, raw)?),
            Type::BYTEA => Val::Bytes(raw.to_vec()),
            Type::INET | Type::CIDR => Val::Str(std::net::IpAddr::from_sql(&Type::INET, raw)?.to_string()),
            Type::INTERVAL => {
                if raw.len() == 16 {
                    let us = i64::from_be_bytes(raw[0..8].try_into()?);
                    let days = i32::from_be_bytes(raw[8..12].try_into()?);
                    let months = i32::from_be_bytes(raw[12..16].try_into()?);
                    Val::Float(us as f64 / 1e6 + days as f64 * 86400.0 + months as f64 * 30.0 * 86400.0)
                } else {
                    Val::Null
                }
            }
            _ => Val::Str(String::from_utf8_lossy(raw).into_owned()),
        })
    }
    fn from_sql_null(_: &Type) -> Result<Self, BoxErr> {
        Ok(Val::Null)
    }
    fn accepts(_: &Type) -> bool {
        true
    }
}

impl Val {
    pub fn is_null(&self) -> bool {
        matches!(self, Val::Null)
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Val::Int(i) => Some(*i),
            Val::Float(f) => Some(*f as i64),
            Val::Numeric(s) => s.parse::<f64>().ok().map(|f| f as i64),
            Val::Bool(b) => Some(*b as i64),
            Val::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Val::Int(i) => Some(*i as f64),
            Val::Float(f) => Some(*f),
            Val::Numeric(s) => s.parse().ok(),
            Val::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Val::Bool(b) => Some(*b),
            Val::Int(i) => Some(*i != 0),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<String> {
        match self {
            Val::Str(s) | Val::Numeric(s) => Some(s.clone()),
            Val::Uuid(u) => Some(u.to_string()),
            Val::Int(i) => Some(i.to_string()),
            Val::Float(f) => Some(crate::util::py_float(*f)),
            Val::Bool(b) => Some(if *b { "True".into() } else { "False".into() }),
            Val::Ts(t) => Some(crate::util::py_isoformat(t)),
            Val::Date(d) => Some(d.format("%Y-%m-%d").to_string()),
            Val::Json(v) => Some(v.to_string()),
            _ => None,
        }
    }
    pub fn as_uuid(&self) -> Option<Uuid> {
        match self {
            Val::Uuid(u) => Some(*u),
            Val::Str(s) => Uuid::parse_str(s).ok(),
            _ => None,
        }
    }
    pub fn as_ts(&self) -> Option<DateTime<Utc>> {
        match self {
            Val::Ts(t) => Some(*t),
            Val::Date(d) => Some(d.and_hms_opt(0, 0, 0)?.and_utc()),
            _ => None,
        }
    }
    pub fn as_date(&self) -> Option<NaiveDate> {
        match self {
            Val::Date(d) => Some(*d),
            Val::Ts(t) => Some(t.date_naive()),
            _ => None,
        }
    }
    pub fn as_json(&self) -> Option<serde_json::Value> {
        match self {
            Val::Json(v) => Some(v.clone()),
            Val::Null => None,
            other => Some(other.to_json()),
        }
    }
    pub fn as_bytes(&self) -> Option<Vec<u8>> {
        match self {
            Val::Bytes(b) => Some(b.clone()),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<Vec<Val>> {
        match self {
            Val::Arr(a) => Some(a.clone()),
            _ => None,
        }
    }
    pub fn as_str_vec(&self) -> Option<Vec<String>> {
        match self {
            Val::Arr(a) => Some(a.iter().filter_map(|v| v.as_str()).collect()),
            _ => None,
        }
    }
    /// FastAPI 의 jsonable_encoder 와 같은 모양
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::Value as J;
        match self {
            Val::Null => J::Null,
            Val::Bool(b) => J::Bool(*b),
            Val::Int(i) => J::from(*i),
            Val::Float(f) => crate::util::json_f64(*f),
            Val::Numeric(s) => {
                if !s.contains('.') {
                    s.parse::<i64>().map(J::from).unwrap_or(J::Null)
                } else {
                    s.parse::<f64>().map(crate::util::json_f64).unwrap_or(J::Null)
                }
            }
            Val::Str(s) => J::String(s.clone()),
            Val::Uuid(u) => J::String(u.to_string()),
            Val::Ts(t) => J::String(crate::util::py_isoformat(t)),
            Val::Date(d) => J::String(d.format("%Y-%m-%d").to_string()),
            Val::Json(v) => v.clone(),
            Val::Bytes(b) => J::String(String::from_utf8_lossy(b).into_owned()),
            Val::Arr(a) => J::Array(a.iter().map(|v| v.to_json()).collect()),
        }
    }
}

/// 디스크 기록을 기다릴 쓰기인지 (위 durable_begin)
pub(super) fn durable_sql(sql: &str) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            // 문장 어디에 있어도 (WITH ... INSERT, 앞에 붙은 주석 등). 잘못 걸려도 그 쓰기가 조금 느려질 뿐이라 넓게 잡는다
            r#"(?i)\b(?:INSERT\s+INTO|UPDATE(?:\s+ONLY)?|DELETE\s+FROM(?:\s+ONLY)?|MERGE\s+INTO|TRUNCATE(?:\s+TABLE)?)\s+(?:"?public"?\.)?"?(?:albums|album_assets|album_members|album_invitations|album_scopes|share_links|favorites|asset_tags|tags|meta_overrides|users)"?(?:[^A-Za-z0-9_]|$)"#,
        )
        .unwrap()
    });
    RE.is_match(sql)
}

/// 행에서 값을 쉽게 꺼내는 도구
pub trait RowExt {
    fn v(&self, i: usize) -> Val;
    fn i64(&self, i: usize) -> i64 {
        self.v(i).as_i64().unwrap_or(0)
    }
    fn oi64(&self, i: usize) -> Option<i64> {
        self.v(i).as_i64()
    }
    fn f64(&self, i: usize) -> f64 {
        self.v(i).as_f64().unwrap_or(0.0)
    }
    fn of64(&self, i: usize) -> Option<f64> {
        self.v(i).as_f64()
    }
    fn bool(&self, i: usize) -> bool {
        self.v(i).as_bool().unwrap_or(false)
    }
    fn obool(&self, i: usize) -> Option<bool> {
        self.v(i).as_bool()
    }
    fn s(&self, i: usize) -> String {
        self.v(i).as_str().unwrap_or_default()
    }
    fn os(&self, i: usize) -> Option<String> {
        self.v(i).as_str()
    }
    fn uuid(&self, i: usize) -> Uuid {
        self.v(i).as_uuid().unwrap_or_default()
    }
    fn ouuid(&self, i: usize) -> Option<Uuid> {
        self.v(i).as_uuid()
    }
    fn ts(&self, i: usize) -> DateTime<Utc> {
        self.v(i).as_ts().unwrap_or_default()
    }
    fn ots(&self, i: usize) -> Option<DateTime<Utc>> {
        self.v(i).as_ts()
    }
    fn odate(&self, i: usize) -> Option<NaiveDate> {
        self.v(i).as_date()
    }
    fn json(&self, i: usize) -> serde_json::Value {
        self.v(i).as_json().unwrap_or(serde_json::Value::Null)
    }
    fn obytes(&self, i: usize) -> Option<Vec<u8>> {
        self.v(i).as_bytes()
    }
    fn strs(&self, i: usize) -> Vec<String> {
        self.v(i).as_str_vec().unwrap_or_default()
    }
    fn len_(&self) -> usize;
    fn vals(&self) -> Vec<Val> {
        (0..self.len_()).map(|i| self.v(i)).collect()
    }
}

impl RowExt for Row {
    fn v(&self, i: usize) -> Val {
        match self.try_get::<_, Val>(i) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("column {i} decode failed: {e}");
                Val::Null
            }
        }
    }
    fn len_(&self) -> usize {
        self.len()
    }
}

