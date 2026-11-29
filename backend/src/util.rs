//! 파이썬 쪽 동작과 같은 모양을 내기 위한 작은 도구들.
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, SecondsFormat, TimeZone, Timelike, Utc};
use rand::RngCore;
use serde_json::Value as J;

/// datetime.isoformat() (UTC aware): 2024-01-02T03:04:05[.123456]+00:00
pub fn py_isoformat(t: &DateTime<Utc>) -> String {
    let base = t.format("%Y-%m-%dT%H:%M:%S").to_string();
    let us = t.nanosecond() / 1000 % 1_000_000;
    if us != 0 {
        format!("{base}.{us:06}+00:00")
    } else {
        format!("{base}+00:00")
    }
}

/// datetime.isoformat() 을 주어진 오프셋(초)로
pub fn py_isoformat_fixed<Tz: TimeZone>(t: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let base = t.format("%Y-%m-%dT%H:%M:%S").to_string();
    let us = t.nanosecond() / 1000 % 1_000_000;
    let off = t.format("%:z").to_string();
    if us != 0 {
        format!("{base}.{us:06}{off}")
    } else {
        format!("{base}{off}")
    }
}

/// UTC 시각 -> "...Z" (파이썬 쪽 _iso: isoformat 의 +00:00 을 Z 로 바꾼 것)
pub fn iso_z(t: &DateTime<Utc>) -> String {
    let s = py_isoformat(t);
    s.trim_end_matches("+00:00").to_string() + "Z"
}

pub fn iso_z_opt(t: Option<DateTime<Utc>>) -> J {
    match t {
        Some(t) => J::String(iso_z(&t)),
        None => J::Null,
    }
}

pub fn iso_opt(t: Option<DateTime<Utc>>) -> J {
    match t {
        Some(t) => J::String(py_isoformat(&t)),
        None => J::Null,
    }
}

/// RFC3339 밀리초 (필요 시)
pub fn rfc3339(t: &DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Micros, true)
}

/// 파이썬 repr(float) 와 비슷하게: 정수면 1.0
pub fn py_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let s = format!("{f}");
    if s.contains('.') || s.contains('e') {
        s
    } else {
        format!("{s}.0")
    }
}

pub fn json_f64(f: f64) -> J {
    serde_json::Number::from_f64(f).map(J::Number).unwrap_or(J::Null)
}

pub fn round_to(f: f64, digits: i32) -> f64 {
    // 파이썬 round(x, n) 은 은행가 반올림이지만 이진 표현 때문에 대부분 같다
    let m = 10f64.powi(digits);
    let v = f * m;
    let r = v.round();
    // 정확히 .5 인 경우 짝수로
    let r = if (v - v.trunc()).abs() == 0.5 { 2.0 * (v / 2.0).round() } else { r };
    r / m
}

pub fn round_json(f: f64, digits: i32) -> J {
    json_f64(round_to(f, digits))
}

/// secrets.token_urlsafe(n)
pub fn token_urlsafe(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

pub fn token_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

pub fn rand_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    b
}

pub fn b64(b: &[u8]) -> String {
    STANDARD.encode(b)
}
pub fn b64url(b: &[u8]) -> String {
    URL_SAFE.encode(b)
}
pub fn b64url_nopad(b: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(b)
}
/// base64.urlsafe_b64decode (패딩을 덧붙여 해석)
pub fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let t = s.trim_end_matches('=');
    URL_SAFE_NO_PAD.decode(t).ok()
}

pub fn now() -> DateTime<Utc> {
    Utc::now()
}

pub fn now_f64() -> f64 {
    Utc::now().timestamp_micros() as f64 / 1e6
}

pub fn sha256(b: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(b).into()
}

pub fn sha256_hex(b: &[u8]) -> String {
    hex::encode(sha256(b))
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    use hmac::{Hmac, Mac};
    let mut m = Hmac::<sha2::Sha256>::new_from_slice(key).expect("hmac key");
    m.update(msg);
    m.finalize().into_bytes().into()
}

pub fn hmac_hex(key: &[u8], msg: &[u8]) -> String {
    hex::encode(hmac_sha256(key, msg))
}

pub fn ct_eq(a: &str, b: &str) -> bool {
    use subtle::ConstantTimeEq;
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// JSON 직렬화 (파이썬 json.dumps(separators=(",", ":"), ensure_ascii=False))
pub fn compact(v: &J) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// 파이썬 json.dumps 기본(ensure_ascii=True, ", " ": ") 모양 — 해시나 서명 입력에 같은 바이트가 필요할 때 쓴다
pub fn py_json_dumps(v: &J, ensure_ascii: bool, compact_sep: bool) -> String {
    let mut out = String::new();
    write_py_json(v, &mut out, ensure_ascii, compact_sep);
    out
}

fn write_py_json(v: &J, out: &mut String, ea: bool, cs: bool) {
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Number(n) => {
            if let Some(f) = n.as_f64().filter(|_| n.is_f64()) {
                out.push_str(&py_float(f));
            } else {
                out.push_str(&n.to_string());
            }
        }
        J::String(s) => write_py_str(s, out, ea),
        J::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(if cs { "," } else { ", " });
                }
                write_py_json(x, out, ea, cs);
            }
            out.push(']');
        }
        J::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push_str(if cs { "," } else { ", " });
                }
                write_py_str(k, out, ea);
                out.push_str(if cs { ":" } else { ": " });
                write_py_json(x, out, ea, cs);
            }
            out.push('}');
        }
    }
}

fn write_py_str(s: &str, out: &mut String, ea: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ea && (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// 파일 이름 부분 (경로의 마지막)
pub fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

pub fn ext_lower(p: &str) -> String {
    let name = basename(p);
    match name.rfind('.') {
        Some(i) if i > 0 => name[i..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// 파이썬 str[:n] (문자 단위 자르기)
pub fn trunc_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn opt_json<T: Into<J>>(v: Option<T>) -> J {
    v.map(Into::into).unwrap_or(J::Null)
}

/// 파이썬 datetime.fromtimestamp(secs, tz=utc) 와 같은 값 (마이크로초에서 짝수 반올림)
pub fn ts_from_epoch(secs: f64) -> DateTime<Utc> {
    let mut whole = secs.floor();
    let mut us = ((secs - whole) * 1e6).round_ties_even();
    if us >= 1e6 {
        whole += 1.0;
        us -= 1e6;
    }
    DateTime::from_timestamp(whole as i64, (us as u32) * 1000).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso() {
        let t = Utc.with_ymd_and_hms(2024, 1, 2, 3, 4, 5).unwrap();
        assert_eq!(py_isoformat(&t), "2024-01-02T03:04:05+00:00");
        assert_eq!(iso_z(&t), "2024-01-02T03:04:05Z");
        let t2 = t + chrono::Duration::microseconds(1500);
        assert_eq!(py_isoformat(&t2), "2024-01-02T03:04:05.001500+00:00");
    }
    #[test]
    fn pyjson() {
        let v = serde_json::json!({"a": [1, 2.0, "한"], "b": null});
        assert_eq!(py_json_dumps(&v, true, false), "{\"a\": [1, 2.0, \"\\ud55c\"], \"b\": null}");
        assert_eq!(py_json_dumps(&v, false, true), "{\"a\":[1,2.0,\"한\"],\"b\":null}");
    }
}

/// 파이썬 str.casefold 와 비슷하게 (정렬·비교용)
pub fn casefold(s: &str) -> String {
    s.to_lowercase().replace('ß', "ss")
}

/// 파이썬 f"{n:,}" (천 단위 쉼표)
pub fn commas_i(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// 파이썬 f"{f:,.Nf}"
pub fn commas_f(f: f64, prec: usize) -> String {
    let s = format!("{:.prec$}", f.abs());
    let (int, frac) = match s.find('.') {
        Some(i) => (&s[..i], &s[i..]),
        None => (s.as_str(), ""),
    };
    let n: i64 = int.parse().unwrap_or(0);
    let body = format!("{}{frac}", commas_i(n));
    if f.is_sign_negative() && f != 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

/// 파이썬 random.Random(문자열) 과 같은 난수열 (MT19937). 같은 씨앗이면 파이썬 판과 같은 결과가 나오게 한다.
pub struct PyRandom {
    mt: [u32; 624],
    idx: usize,
}

impl PyRandom {
    fn init_genrand(s: u32) -> [u32; 624] {
        let mut mt = [0u32; 624];
        mt[0] = s;
        for i in 1..624 {
            mt[i] = 1812433253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        mt
    }

    pub fn from_key(key: &[u32]) -> Self {
        let mut mt = Self::init_genrand(19650218);
        let n = 624usize;
        let klen = key.len().max(1);
        let (mut i, mut j) = (1usize, 0usize);
        let mut k = n.max(klen);
        while k > 0 {
            let kv = key.get(j).copied().unwrap_or(0);
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1664525)).wrapping_add(kv).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= n {
                mt[0] = mt[n - 1];
                i = 1;
            }
            if j >= klen {
                j = 0;
            }
            k -= 1;
        }
        k = n - 1;
        while k > 0 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i >= n {
                mt[0] = mt[n - 1];
                i = 1;
            }
            k -= 1;
        }
        mt[0] = 0x8000_0000;
        PyRandom { mt, idx: 624 }
    }

    /// random.Random(s) (str 씨앗, version 2: 문자열 바이트 + sha512 를 큰 정수로)
    pub fn from_str(s: &str) -> Self {
        use sha2::Digest;
        let mut be: Vec<u8> = s.as_bytes().to_vec();
        be.extend_from_slice(&sha2::Sha512::digest(s.as_bytes()));
        let first = be.iter().position(|b| *b != 0).unwrap_or(be.len());
        let mut le: Vec<u8> = be[first..].iter().rev().copied().collect();
        while le.len() % 4 != 0 {
            le.push(0);
        }
        let mut key: Vec<u32> = le.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        if key.is_empty() {
            key.push(0);
        }
        Self::from_key(&key)
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.idx >= 624 {
            for k in 0..624 {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % 624] & 0x7fff_ffff);
                let mut v = self.mt[(k + 397) % 624] ^ (y >> 1);
                if y & 1 != 0 {
                    v ^= 0x9908_b0df;
                }
                self.mt[k] = v;
            }
            self.idx = 0;
        }
        let mut y = self.mt[self.idx];
        self.idx += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    fn getrandbits(&mut self, k: u32) -> u64 {
        if k == 0 {
            return 0;
        }
        if k <= 32 {
            return (self.next_u32() >> (32 - k)) as u64;
        }
        // 64비트까지: 낮은 32비트부터 채운다 (파이썬과 같은 순서)
        let lo = self.next_u32() as u64;
        let hi = (self.next_u32() >> (64 - k)) as u64;
        lo | (hi << 32)
    }

    /// _randbelow(n): 0 <= r < n
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let k = usize::BITS - n.leading_zeros();
        loop {
            let r = self.getrandbits(k) as usize;
            if r < n {
                return r;
            }
        }
    }

    /// randrange(start, stop)
    pub fn randrange(&mut self, start: usize, stop: usize) -> usize {
        start + self.below(stop - start)
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

#[cfg(test)]
mod pyrandom_tests {
    use super::PyRandom;
    #[test]
    fn matches_python() {
        // python: r = random.Random("abc"); [r.randrange(0, 1000) for _ in range(5)]; x = list(range(12)); r.shuffle(x)
        let mut r = PyRandom::from_str("abc");
        let a: Vec<usize> = (0..5).map(|_| r.randrange(0, 1000)).collect();
        let mut x: Vec<usize> = (0..12).collect();
        r.shuffle(&mut x);
        println!("{a:?} {x:?}");
        assert_eq!(format!("{a:?} {x:?}"), "[790, 571, 471, 726, 939] [9, 6, 3, 8, 10, 7, 1, 0, 4, 2, 11, 5]");
    }
}
