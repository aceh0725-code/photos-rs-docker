//! 동영상 상세 메타데이터 (예전 worker/vmeta.py): ffprobe(JSON) 출력을 정리해서 DB 에 저장한다.
//! 값이 없으면 null 로 둔다. 파일 시스템 시각, 파일명, 영상 내용으로 촬영 시각·장소·설정을 만들어 넣지 않는다.
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use chrono::{NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::{json, Map, Value as J};

use super::vdevice;
use crate::config::Settings;
use crate::db::{Db, RowExt};

pub const VERSION: i64 = 4; // 3: 삼성 smta/mdln. 4: 썸네일이 든 큰 smta 의 mdln. 기기 이름이 이미 있는 것은 다시 읽지 않는다
const MAX_OUTPUT: usize = 4_000_000;
const MAX_TAGS: usize = 200;
const MAX_TAG_LEN: usize = 2000;

#[derive(Debug)]
pub struct ProbeError(pub &'static str);

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for ProbeError {}

/// 파이썬 float(v) 처럼: 숫자이거나 숫자 문자열. 유한한 값만.
pub fn num(v: Option<&J>) -> Option<f64> {
    let f = match v? {
        J::Number(n) => n.as_f64()?,
        J::String(s) => py_float_str(s)?,
        J::Bool(b) => *b as i64 as f64,
        _ => return None,
    };
    f.is_finite().then_some(f)
}

pub fn py_float_str(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let l = t.to_lowercase();
    match l.trim_start_matches(['+', '-']) {
        "nan" | "inf" | "infinity" => return None,
        _ => {}
    }
    t.replace('_', "").parse::<f64>().ok()
}

pub fn int(v: Option<&J>) -> Option<i64> {
    if let Some(J::Number(n)) = v {
        if let Some(i) = n.as_i64() {
            return (i.unsigned_abs() < (1u64 << 62)).then_some(i);
        }
    }
    let f = num(v)?;
    (f.abs() < 2f64.powi(62)).then(|| f.trunc() as i64)
}

/// 파이썬 str(v)
pub fn py_str(v: &J) -> String {
    match v {
        J::String(s) => s.clone(),
        J::Null => "None".into(),
        J::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    }
}

/// '30000/1001' → 29.97. 분모가 0 이거나 값이 올바르지 않으면 None (0 이하도 None)
pub fn parse_fraction(v: Option<&J>) -> Option<f64> {
    let v = v?;
    if v.is_null() {
        return None;
    }
    let s = py_str(v);
    let r = if let Some(c) = re!(r"^\s*(-?\d+(?:\.\d+)?)\s*/\s*(-?\d+(?:\.\d+)?)\s*$").captures(&s) {
        let den: f64 = c[2].parse().ok()?;
        if den == 0.0 {
            return None;
        }
        c[1].parse::<f64>().ok()? / den
    } else {
        num(Some(&J::String(s)))?
    };
    (r.is_finite() && r > 0.0).then_some(r)
}

fn is_ctrl(c: char) -> bool {
    matches!(c as u32, 0x00..=0x08 | 0x0b..=0x1f | 0x7f)
}

fn clean(v: &J) -> Option<String> {
    if v.is_null() {
        return None;
    }
    let s: String = py_str(v).chars().filter(|c| !is_ctrl(*c)).collect();
    let s: String = s.trim().chars().take(MAX_TAG_LEN).collect();
    (!s.is_empty()).then_some(s)
}

/// 태그 정리 (키 그대로, 값은 글자로)
pub fn tags(d: Option<&J>) -> Map<String, J> {
    let mut out = Map::new();
    if let Some(J::Object(m)) = d {
        for (k, v) in m {
            if out.len() >= MAX_TAGS {
                break;
            }
            if let Some(s) = clean(v) {
                out.insert(k.clone(), J::String(s));
            }
        }
    }
    out
}

pub fn lower(t: &Map<String, J>) -> Map<String, J> {
    let mut out = Map::new();
    for (k, v) in t {
        out.insert(k.to_lowercase(), v.clone());
    }
    out
}

fn first(t: &Map<String, J>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(J::String(s)) = t.get(*k) {
            if !s.is_empty() {
                return Some(s.clone());
            }
        }
    }
    None
}

fn sget<'a>(m: &'a Map<String, J>, k: &str) -> Option<&'a J> {
    m.get(k).filter(|v| !v.is_null())
}

/// 파이썬 `x or None` (빈 글자·0·빈 목록이면 None)
fn or_none(v: Option<&J>) -> J {
    match v {
        None | Some(J::Null) => J::Null,
        Some(J::String(s)) if s.is_empty() => J::Null,
        Some(J::Bool(false)) => J::Null,
        Some(J::Number(n)) if n.as_f64() == Some(0.0) => J::Null,
        Some(J::Array(a)) if a.is_empty() => J::Null,
        Some(J::Object(o)) if o.is_empty() => J::Null,
        Some(v) => v.clone(),
    }
}

fn truthy(v: Option<&J>) -> bool {
    !or_none(v).is_null()
}

pub fn run_ffprobe(path: &Path, timeout: f64) -> Result<J, ProbeError> {
    let mut c = Command::new("ffprobe");
    c.args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-probesize", "50M", "-analyzeduration", "10M", "-i"]);
    c.arg(path);
    let o = match crate::proc::run(c, Duration::from_secs_f64(timeout.max(0.1))) {
        Ok(o) => o,
        Err(crate::proc::ProcError::Timeout) => return Err(ProbeError("timeout")),
        Err(crate::proc::ProcError::Spawn(e)) if e.kind() == std::io::ErrorKind::NotFound => return Err(ProbeError("ffprobe_missing")),
        Err(_) => return Err(ProbeError("ffprobe_failed")),
    };
    if o.stdout.len() > MAX_OUTPUT {
        return Err(ProbeError("output_too_large"));
    }
    if o.code != 0 {
        let has = |n: &[u8]| o.stderr.windows(n.len()).any(|w| w == n);
        return Err(ProbeError(if has(b"Invalid data") || has(b"moov atom") { "unsupported" } else { "ffprobe_failed" }));
    }
    let info: J = serde_json::from_slice(&o.stdout).map_err(|_| ProbeError("bad_output"))?;
    if !info.is_object() {
        return Err(ProbeError("bad_output"));
    }
    Ok(info)
}

/// (시각, UTC 와의 차이 초(없으면 None), 판정)
pub fn parse_time(raw: &str) -> Option<(NaiveDateTime, Option<i32>, &'static str)> {
    let s = raw.trim();
    let c = re!(r"^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2}):(\d{2})(\.\d+)?\s*(Z|[+-]\d{2}:?\d{2})?$").captures(s)?;
    let n = |i: usize| c[i].parse::<u32>().unwrap_or(99);
    let frac: f64 = c.get(7).map(|m| m.as_str().parse().unwrap_or(0.0)).unwrap_or(0.0);
    let d = NaiveDate::from_ymd_opt(c[1].parse().ok()?, n(2), n(3))?;
    let dt = d.and_hms_micro_opt(n(4), n(5), n(6), (frac * 1e6) as u32)?;
    let Some(z) = c.get(8).map(|m| m.as_str()) else { return Some((dt, None, "unknown")) };
    if z == "Z" {
        return Some((dt, Some(0), "utc"));
    }
    let sign = if z.starts_with('+') { 1 } else { -1 };
    let hh: i32 = z[1..3].parse().ok()?;
    let mm: i32 = z[z.len() - 2..].parse().ok()?;
    if hh > 23 || mm > 59 {
        return None;
    }
    let off = sign * (hh * 3600 + mm * 60);
    Some((dt, Some(off), if off == 0 { "utc" } else { "offset" }))
}

fn plausible(dt: &NaiveDateTime, off: Option<i32>) -> bool {
    use chrono::Datelike;
    let utc = Utc.from_utc_datetime(&(*dt - chrono::Duration::seconds(off.unwrap_or(0) as i64)));
    dt.year() >= 1990 && utc < Utc::now() + chrono::Duration::days(2)
}

fn naive_iso(dt: &NaiveDateTime) -> String {
    use chrono::Timelike;
    let base = dt.format("%Y-%m-%dT%H:%M:%S").to_string();
    let us = dt.nanosecond() / 1000;
    if us != 0 {
        format!("{base}.{us:06}")
    } else {
        base
    }
}

/// 촬영 시각 후보를 우선순위대로 보고 처음으로 올바른 값을 쓴다
pub fn captured(fmt_l: &Map<String, J>, vid_l: &Map<String, J>) -> Map<String, J> {
    let cands = [
        ("com.apple.quicktime.creationdate", fmt_l.get("com.apple.quicktime.creationdate")),
        ("format.creation_time", fmt_l.get("creation_time")),
        ("stream.creation_time", vid_l.get("creation_time")),
        ("format.date", fmt_l.get("date")),
    ];
    let mut out = Map::new();
    for (source, raw) in cands {
        let Some(J::String(raw)) = raw else { continue };
        if raw.is_empty() {
            continue;
        }
        let Some((dt, off, tz)) = parse_time(raw) else { continue };
        if !plausible(&dt, off) {
            continue;
        }
        let at = if tz == "utc" || tz == "offset" {
            let utc = Utc.from_utc_datetime(&(dt - chrono::Duration::seconds(off.unwrap_or(0) as i64)));
            J::String(crate::util::iso_z(&utc))
        } else {
            J::Null
        };
        out.insert("captured_at".into(), at);
        out.insert("captured_at_raw".into(), J::String(raw.clone()));
        out.insert("captured_at_source".into(), J::String(source.into()));
        out.insert("timezone_status".into(), J::String(tz.into()));
        out.insert("captured_at_local".into(), if tz != "utc" { J::String(naive_iso(&dt)) } else { J::Null });
        return out;
    }
    for k in ["captured_at", "captured_at_raw", "captured_at_source", "timezone_status", "captured_at_local"] {
        out.insert(k.into(), J::Null);
    }
    out
}

pub fn location(fmt_l: &Map<String, J>) -> Map<String, J> {
    let raw = first(fmt_l, &["com.apple.quicktime.location.iso6709", "location", "location-eng"]);
    let mut out = Map::new();
    out.insert("latitude".into(), J::Null);
    out.insert("longitude".into(), J::Null);
    out.insert("altitude".into(), J::Null);
    out.insert("location_raw".into(), raw.clone().map(J::String).unwrap_or(J::Null));
    let Some(raw) = raw else { return out };
    let Some(m) = re!(r"^\s*([+-]\d{1,3}(?:\.\d+)?)([+-]\d{1,3}(?:\.\d+)?)([+-]\d+(?:\.\d+)?)?").captures(&raw) else { return out };
    let (Some(lat), Some(lon)) = (py_float_str(&m[1]), py_float_str(&m[2])) else { return out };
    if !((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)) || (lat == 0.0 && lon == 0.0) {
        return out;
    }
    out.insert("latitude".into(), json!(lat));
    out.insert("longitude".into(), json!(lon));
    out.insert("altitude".into(), m.get(3).and_then(|a| py_float_str(a.as_str())).map(|a| json!(a)).unwrap_or(J::Null));
    out
}

/// 파이썬 f"{x:g}"
pub fn py_g(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let exp = x.abs().log10().floor() as i32;
    if !(-5..6).contains(&exp) {
        let s = format!("{:.5e}", x);
        let (m, e) = s.split_once('e').unwrap();
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    }
    let prec = (5 - exp).max(0) as usize;
    let s = format!("{:.*}", prec, x);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn level(codec: Option<&str>, lv: Option<&J>) -> J {
    let Some(n) = int(lv) else { return J::Null };
    if n <= 0 {
        return J::Null;
    }
    J::String(match codec {
        Some("h264") => py_g(n as f64 / 10.0),
        Some("hevc") => py_g(n as f64 / 30.0),
        _ => n.to_string(),
    })
}

fn codec_display(name: &str) -> Option<&'static str> {
    Some(match name {
        "h264" => "H.264 / AVC",
        "hevc" => "H.265 / HEVC",
        "av1" => "AV1",
        "vp9" => "VP9",
        "vp8" => "VP8",
        "mpeg4" => "MPEG-4 Part 2",
        "mpeg2video" => "MPEG-2",
        "mjpeg" => "Motion JPEG",
        "prores" => "Apple ProRes",
        "wmv3" => "WMV 9",
        "h263" => "H.263",
        "aac" => "AAC",
        "mp3" => "MP3",
        "opus" => "Opus",
        "vorbis" => "Vorbis",
        "ac3" => "Dolby Digital (AC-3)",
        "eac3" => "Dolby Digital Plus (E-AC-3)",
        "flac" => "FLAC",
        "alac" => "Apple Lossless (ALAC)",
        "amr_nb" => "AMR-NB",
        "amr_wb" => "AMR-WB",
        "pcm_s16le" => "PCM 16-bit",
        "pcm_s24le" => "PCM 24-bit",
        "pcm_s16be" => "PCM 16-bit (BE)",
        "wmav2" => "WMA 2",
        _ => return None,
    })
}

fn codec(name: Option<&J>, long_name: Option<&J>) -> J {
    let nm = name.and_then(|n| n.as_str()).map(|s| s.to_string());
    let disp = nm
        .as_deref()
        .and_then(codec_display)
        .map(|s| J::String(s.into()))
        .or_else(|| truthy(long_name).then(|| long_name.cloned().unwrap()))
        .unwrap_or_else(|| match nm.as_deref() {
            Some(n) if !n.is_empty() => J::String(n.to_uppercase()),
            _ => J::Null,
        });
    json!({"name": name.cloned().unwrap_or(J::Null), "display": disp})
}

fn ratio(v: Option<&J>) -> J {
    match v {
        None | Some(J::Null) => J::Null,
        Some(J::String(s)) if s == "0:1" || s == "N/A" => J::Null,
        Some(v) => v.clone(),
    }
}

fn video(s: &Map<String, J>) -> J {
    let tags_l = lower(&tags(s.get("tags")));
    let side: Vec<&Map<String, J>> = s.get("side_data_list").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_object()).collect()).unwrap_or_default();
    let all_side: Vec<&J> = s.get("side_data_list").and_then(|v| v.as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let mut rot_raw = side.iter().find(|sd| sd.contains_key("rotation")).and_then(|sd| num(sd.get("rotation")));
    if rot_raw.is_none() {
        rot_raw = num(tags_l.get("rotate"));
    }
    let rotation = rot_raw.map(|r| ((-r).round_ties_even() as i64).rem_euclid(360));
    let (w, h) = (int(s.get("width")), int(s.get("height")));
    let (dw, dh) = if matches!(rotation, Some(90) | Some(270)) { (h, w) } else { (w, h) };
    let (fr, avg) = (parse_fraction(s.get("r_frame_rate")), parse_fraction(s.get("avg_frame_rate")));
    let types: Vec<String> = all_side.iter().filter_map(|x| x.as_object()).map(|sd| sd.get("side_data_type").map(py_str).unwrap_or_default().to_lowercase()).collect();
    let transfer = or_none(s.get("color_transfer"));
    let hdr = match transfer.as_str() {
        Some("smpte2084") => J::String("HDR10 (PQ)".into()),
        Some("arib-std-b67") => J::String("HLG".into()),
        _ => J::Null,
    };
    let cname = s.get("codec_name").and_then(|v| v.as_str());
    let differs = matches!((fr, avg), (Some(f), Some(a)) if (f - a).abs() / f > 0.01);
    json!({
        "index": int(s.get("index")), "codec": codec(s.get("codec_name"), s.get("codec_long_name")), "profile": or_none(s.get("profile")),
        "level": level(cname, s.get("level")), "width": w, "height": h, "display_width": dw, "display_height": dh,
        "display_aspect_ratio": ratio(s.get("display_aspect_ratio")), "sample_aspect_ratio": ratio(s.get("sample_aspect_ratio")),
        "frame_rate": fr, "average_frame_rate": avg, "frame_rate_differs": differs,
        "bit_rate": int(s.get("bit_rate")), "pixel_format": or_none(s.get("pix_fmt")),
        "bits_per_raw_sample": int(s.get("bits_per_raw_sample")),
        "color_space": or_none(s.get("color_space")), "color_primaries": or_none(s.get("color_primaries")),
        "color_transfer": transfer, "color_range": or_none(s.get("color_range")),
        "hdr": hdr, "dolby_vision": types.iter().any(|t| t.contains("dovi") || t.contains("dolby vision")),
        "has_hdr_metadata": types.iter().any(|t| t.contains("mastering display") || t.contains("content light")),
        "rotation": rotation, "frames": int(s.get("nb_frames")),
    })
}

fn audio(s: &Map<String, J>) -> J {
    let tags_l = lower(&tags(s.get("tags")));
    let lang = match tags_l.get("language") {
        Some(J::String(l)) if l != "und" => J::String(l.clone()),
        _ => J::Null,
    };
    json!({
        "index": int(s.get("index")), "codec": codec(s.get("codec_name"), s.get("codec_long_name")), "profile": or_none(s.get("profile")),
        "sample_rate": int(s.get("sample_rate")), "channels": int(s.get("channels")), "channel_layout": or_none(s.get("channel_layout")),
        "bit_rate": int(s.get("bit_rate")), "language": lang,
    })
}

fn container(f: &Map<String, J>, path: &Path, brand: Option<String>) -> J {
    let fname = f.get("format_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let names: Vec<&str> = fname.split(',').collect();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let brand_label = |b: &str| -> Option<&'static str> {
        Some(match b {
            "qt" => "QuickTime MOV",
            "isom" | "mp42" | "mp41" | "avc1" => "MP4",
            "M4V " => "M4V",
            "3gp4" | "3gp5" => "3GP",
            "heic" => "HEIF",
            _ => return None,
        })
    };
    let label: Option<String> = if names.contains(&"matroska") {
        Some(if ext == "webm" { "WebM" } else { "Matroska (MKV)" }.into())
    } else if names.contains(&"mov") {
        Some(
            brand_label(brand.as_deref().unwrap_or(""))
                .unwrap_or(match ext.as_str() {
                    "mov" => "QuickTime MOV",
                    "mp4" | "m4v" => "MP4",
                    "3gp" | "3g2" => "3GP",
                    _ => "MP4/MOV 계열",
                })
                .to_string(),
        )
    } else if names.contains(&"avi") {
        Some("AVI".into())
    } else {
        None
    };
    let label = label.map(J::String).unwrap_or_else(|| if !names.is_empty() && !names[0].is_empty() { J::String(names[0].to_uppercase()) } else { J::Null });
    json!({"format": or_none(f.get("format_name")), "format_long": or_none(f.get("format_long_name")), "label": label,
           "brand": brand.map(J::String).unwrap_or(J::Null)})
}

/// ffprobe JSON → (status, 정리한 값, 원본 태그)
pub fn normalize(info: &J, path: &Path) -> Result<(&'static str, J, J), ProbeError> {
    let empty = Map::new();
    let fmt = info.get("format").and_then(|v| v.as_object()).unwrap_or(&empty);
    let streams: Vec<&Map<String, J>> = info.get("streams").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_object()).collect()).unwrap_or_default();
    if fmt.is_empty() && streams.is_empty() {
        return Err(ProbeError("no_streams"));
    }
    let fmt_tags = tags(fmt.get("tags"));
    let fmt_l = lower(&fmt_tags);
    let ctype = |s: &Map<String, J>| s.get("codec_type").and_then(|v| v.as_str()).map(|x| x.to_string());
    let vstreams: Vec<&&Map<String, J>> = streams
        .iter()
        .filter(|s| ctype(s).as_deref() == Some("video") && !truthy(s.get("disposition").and_then(|d| d.get("attached_pic"))))
        .collect();
    let astreams: Vec<&&Map<String, J>> = streams.iter().filter(|s| ctype(s).as_deref() == Some("audio")).collect();
    let vid = vstreams.first().map(|s| video(s)).unwrap_or(J::Null);
    let vid_l = vstreams.first().map(|s| lower(&tags(s.get("tags")))).unwrap_or_default();
    let make = first(&fmt_l, &["com.apple.quicktime.make", "make", "com.android.manufacturer"]);
    let model = first(&fmt_l, &["com.apple.quicktime.model", "model", "com.android.model"]);
    let android = first(&fmt_l, &["com.android.version"]);
    let software = first(&fmt_l, &["com.apple.quicktime.software", "software"]).or_else(|| android.map(|a| format!("Android {a}")));
    let encoder = first(&fmt_l, &["encoder"]).or_else(|| first(&vid_l, &["encoder"]));
    let mut data = Map::new();
    data.insert("container".into(), container(fmt, path, first(&fmt_l, &["major_brand"])));
    data.insert("compatible_brands".into(), json!(first(&fmt_l, &["compatible_brands"])));
    data.insert("duration_seconds".into(), json!(num(fmt.get("duration"))));
    data.insert("bit_rate".into(), json!(int(fmt.get("bit_rate"))));
    data.insert("size_bytes".into(), json!(int(fmt.get("size"))));
    let mut counts = Map::new();
    for k in ["video", "audio", "subtitle", "data"] {
        counts.insert(k.into(), json!(streams.iter().filter(|s| ctype(s).as_deref() == Some(k)).count()));
    }
    data.insert("stream_counts".into(), J::Object(counts));
    data.extend(captured(&fmt_l, &vid_l));
    data.extend(location(&fmt_l));
    data.insert(
        "device".into(),
        json!({"make": make, "model": model, "lens_model": first(&fmt_l, &["com.apple.quicktime.camera.lens_model", "lens_model", "lens"]),
               "recording_software": software, "encoder": encoder}),
    );
    data.insert(
        "settings".into(),
        json!({"iso": int(first(&fmt_l, &["iso", "com.apple.quicktime.camera.iso"]).map(J::String).as_ref()),
               "aperture": num(first(&fmt_l, &["fnumber", "aperture"]).map(J::String).as_ref()),
               "shutter": first(&fmt_l, &["exposure_time", "shutter_speed"]),
               "focal_length_35mm": num(first(&fmt_l, &["com.apple.quicktime.camera.focal_length.35mm_equivalent"]).map(J::String).as_ref()),
               "exposure_bias": num(first(&fmt_l, &["exposure_bias", "exposure_compensation"]).map(J::String).as_ref())}),
    );
    let has_vid = !vid.is_null();
    data.insert("video".into(), vid);
    data.insert("audio".into(), astreams.first().map(|s| audio(s)).unwrap_or(J::Null));
    data.insert("audio_stream_count".into(), json!(astreams.len()));
    data.insert("has_audio".into(), J::Bool(!astreams.is_empty()));
    let raw_streams: Vec<J> = streams
        .iter()
        .filter(|s| truthy(s.get("tags")))
        .map(|s| json!({"index": int(s.get("index")), "type": s.get("codec_type").cloned().unwrap_or(J::Null), "tags": tags(s.get("tags"))}))
        .take(16)
        .collect();
    let mut raw = Map::new();
    raw.insert("format".into(), J::Object(fmt_tags));
    raw.insert("streams".into(), J::Array(raw_streams));
    merge_device(&mut data, &mut raw, info, path, &fmt_l);
    Ok((if has_vid { "completed" } else { "partial" }, J::Object(data), J::Object(raw)))
}

/// vdevice 가 여러 곳에서 찾은 기기 정보·촬영 설정·위치를 합친다. ffprobe 태그에서 이미 얻은 값은 덮어쓰지 않는다.
fn merge_device(data: &mut Map<String, J>, raw: &mut Map<String, J>, info: &J, path: &Path, fmt_l: &Map<String, J>) {
    let extra = vdevice::collect(path, info, fmt_l);
    let dev = extra["device"].as_object().cloned().unwrap_or_default();
    let cur = data.get_mut("device").and_then(|d| d.as_object_mut()).unwrap();
    for k in ["make", "model", "lens_model"] {
        if !truthy(cur.get(k)) {
            cur.insert(k.into(), dev.get(k).cloned().unwrap_or(J::Null));
        }
    }
    let mk = vdevice::norm_make(cur.get("make").and_then(|v| v.as_str()));
    cur.insert("make".into(), json!(mk));
    let md = cur.get("model").and_then(|v| v.as_str()).map(|s| s.to_string());
    let disp = vdevice::display(mk.as_deref(), md.as_deref());
    cur.insert("firmware".into(), dev.get("firmware").cloned().unwrap_or(J::Null));
    cur.insert("model_code".into(), dev.get("model_code").cloned().unwrap_or(J::Null));
    cur.insert("display".into(), disp);
    cur.insert("sources".into(), dev.get("sources").cloned().filter(|v| truthy(Some(v))).unwrap_or_else(|| json!({})));
    cur.insert("inferred".into(), dev.get("inferred").cloned().filter(|v| truthy(Some(v))).unwrap_or_else(|| json!([])));
    let st = data.get_mut("settings").and_then(|d| d.as_object_mut()).unwrap();
    let mut used = false;
    if let Some(es) = extra["settings"].as_object() {
        for (k, v) in es {
            if k.starts_with('_') {
                continue;
            }
            if st.get(k).map(|x| x.is_null()).unwrap_or(true) {
                st.insert(k.clone(), v.clone());
                used = true;
            }
        }
    }
    let ct = st.get("color_temperature").cloned().unwrap_or(J::Null);
    st.insert("color_temperature".into(), ct);
    st.insert("source".into(), if used { extra["settings"].get("_source").cloned().unwrap_or(J::Null) } else { J::Null });
    if let Some(loc) = extra.get("location").filter(|l| l.is_object()) {
        if data.get("latitude").map(|v| v.is_null()).unwrap_or(true) {
            data.insert("latitude".into(), loc["latitude"].clone());
            data.insert("longitude".into(), loc["longitude"].clone());
            data.insert("altitude".into(), loc.get("altitude").cloned().unwrap_or(J::Null));
            data.insert("location_source".into(), loc["source"].clone());
        }
    }
    let r = &extra["raw"];
    if truthy(r.get("boxes")) || truthy(r.get("strings")) {
        raw.insert("device_probe".into(), r.clone());
    }
}

pub fn extract(path: &Path, timeout: f64) -> Result<(&'static str, J, J), ProbeError> {
    normalize(&run_ffprobe(path, timeout)?, path)
}

/// jsonb 와 text 에는 NUL 을 넣을 수 없다
pub fn nonul(v: J) -> J {
    match v {
        J::String(s) => J::String(s.replace('\0', "")),
        J::Object(m) => J::Object(m.into_iter().map(|(k, x)| (k.replace('\0', ""), nonul(x))).collect()),
        J::Array(a) => J::Array(a.into_iter().map(nonul).collect()),
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn store(conn: &Db, asset_id: uuid::Uuid, status: &str, data: J, raw: J, error: Option<&str>, fsize: Option<i64>, mtime: Option<i64>) -> anyhow::Result<()> {
    let (data, raw) = (nonul(data), nonul(raw));
    conn.exec(
        "INSERT INTO video_metadata (asset_id, status, extractor_version, file_size, mtime_ns, data, raw_tags, error, updated_at) \
         VALUES (%s, %s, %s, %s, %s, %s, %s, %s, now()) ON CONFLICT (asset_id) DO UPDATE SET status = excluded.status, \
         extractor_version = excluded.extractor_version, file_size = excluded.file_size, mtime_ns = excluded.mtime_ns, \
         data = excluded.data, raw_tags = excluded.raw_tags, error = excluded.error, updated_at = now()",
        crate::args![asset_id, status, VERSION, fsize, mtime, data.clone(), raw, error.map(|e| e.replace('\0', ""))],
    )
    .await?;
    if let (Some(la), Some(lo)) = (data.get("latitude").and_then(|v| v.as_f64()), data.get("longitude").and_then(|v| v.as_f64())) {
        // 이미 색인된 동영상도 지도에 나오도록, 아직 위치가 비어 있을 때만 채운다
        conn.exec(
            "UPDATE asset_metadata SET gps_latitude = %s, gps_longitude = %s WHERE asset_id = %s AND gps_latitude IS NULL AND gps_longitude IS NULL",
            crate::args![la, lo, asset_id],
        )
        .await?;
    }
    Ok(())
}

/// 아직 추출하지 않았거나, 파일/추출기 버전이 바뀐 동영상을 차례로 추출한다
pub async fn scan_pending(conn: &Db, settings: &Settings, stop: &super::Stop, budget: f64, batch: i64) -> anyhow::Result<J> {
    let t0 = Instant::now();
    let (mut done, mut failed) = (0, 0);
    while t0.elapsed().as_secs_f64() < budget && !stop.is_set() {
        let rows = conn
            .q(
                "SELECT a.id, a.source_key, a.relative_path, a.file_size, a.mtime_ns FROM assets a \
                 LEFT JOIN video_metadata v ON v.asset_id = a.id \
                 WHERE a.media_type = 'video' AND a.status IN ('active', 'processing') AND (v.asset_id IS NULL OR v.extractor_version < 2 OR (v.extractor_version < %s AND v.data -> 'device' ->> 'model' IS NULL) \
                 OR v.file_size IS DISTINCT FROM a.file_size OR v.mtime_ns IS DISTINCT FROM a.mtime_ns) \
                 ORDER BY a.effective_time DESC NULLS LAST, a.id LIMIT %s",
                crate::args![VERSION, batch],
            )
            .await?;
        if rows.is_empty() {
            break;
        }
        let before = done + failed;
        for r in &rows {
            if stop.is_set() || t0.elapsed().as_secs_f64() >= budget {
                break;
            }
            let (aid, skey, rel, fsize, mtime) = (r.uuid(0), r.s(1), r.s(2), r.oi64(3), r.oi64(4));
            let full = settings.sources.iter().find(|s| s.key == skey).and_then(|s| super::full_path(s, &rel).ok());
            let st = full.as_ref().and_then(|p| std::fs::symlink_metadata(p).ok());
            let (Some(full), Some(st)) = (full, st) else {
                store(conn, aid, "failed", json!({}), json!({}), Some("file_missing"), fsize, mtime).await?;
                failed += 1;
                continue;
            };
            if (Some(st.len() as i64), Some(super::mtime_ns(&st))) != (fsize, mtime) {
                continue; // 바뀌는 중이다. 재색인이 끝난 뒤 다시 본다.
            }
            let timeout = settings.ffprobe_timeout_seconds;
            let p2 = full.clone();
            let res = tokio::task::spawn_blocking(move || extract(&p2, timeout)).await?;
            match res {
                Ok((status, data, raw)) => {
                    store(conn, aid, status, data, raw, None, fsize, mtime).await?;
                    done += 1;
                }
                Err(e) => {
                    if e.0 == "ffprobe_missing" {
                        tracing::warn!("ffprobe not found; video metadata skipped");
                        return Ok(json!({"extracted": done, "failed": failed, "error": e.0}));
                    }
                    store(conn, aid, if e.0 == "unsupported" { "unsupported" } else { "failed" }, json!({}), json!({}), Some(e.0), fsize, mtime).await?;
                    failed += 1;
                }
            }
        }
        if done + failed == before {
            break;
        }
    }
    Ok(json!({"extracted": done, "failed": failed}))
}

#[allow(dead_code)]

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers() {
        assert_eq!(py_g(4.0), "4");
        assert_eq!(py_g(4.1), "4.1");
        assert_eq!(py_g(5.1), "5.1");
        assert_eq!(py_g(153.0 / 30.0), "5.1");
        assert_eq!(parse_fraction(Some(&json!("30000/1001"))).map(|f| (f * 100.0).round()), Some(2997.0));
        assert_eq!(parse_fraction(Some(&json!("0/0"))), None);
        let (dt, off, tz) = parse_time("2024-05-01T10:20:30.5+09:00").unwrap();
        assert_eq!((naive_iso(&dt).as_str(), off, tz), ("2024-05-01T10:20:30.500000", Some(32400), "offset"));
        let mut m = Map::new();
        m.insert("location".into(), json!("+37.5665+126.9780+038.000/"));
        let l = location(&m);
        assert_eq!(l["latitude"], json!(37.5665));
        assert_eq!(l["altitude"], json!(38.0));
    }
}
