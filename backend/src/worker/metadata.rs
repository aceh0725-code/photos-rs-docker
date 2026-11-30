//! 사진/동영상 메타데이터 추출 (예전 worker/metadata.py). 픽셀은 디코딩하지 않고 헤더/EXIF/ffprobe 출력만 읽는다.
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use chrono::{DateTime, Datelike, FixedOffset, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::{Map, Value as J};

use super::vmeta;
use super::JobErr;

const MIN_YEAR: i32 = 1990;
pub const ALT_MIN: f64 = -1000.0;
pub const ALT_MAX: f64 = 20000.0;
const INT4_MAX: i64 = i32::MAX as i64;

#[derive(Debug, Default, Clone)]
pub struct Meta {
    pub mime_type: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub orientation: Option<i64>,
    pub capture_time: Option<DateTime<Utc>>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub iso: Option<i64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<f64>,
    pub focal_length: Option<f64>,
    pub gps_latitude: Option<f64>,
    pub gps_longitude: Option<f64>,
    pub gps_altitude_m: Option<f64>,
    pub gps_altitude_ref: Option<i64>,
    pub capture_tz: Option<String>,
    pub capture_tz_min: Option<i64>,
    pub duration_seconds: Option<f64>,
}

fn media(e: &str) -> JobErr {
    JobErr::Media(e.into())
}

fn text(v: Option<String>) -> Option<String> {
    let v = v?;
    let v = v.split('\0').next().unwrap_or("");
    let s: String = v.chars().filter(|c| !matches!(*c as u32, 0x00..=0x08 | 0x0b..=0x1f | 0x7f)).collect();
    let s: String = s.trim().chars().take(200).collect();
    (!s.is_empty()).then_some(s)
}

fn int4(v: Option<i64>) -> Option<i64> {
    v.filter(|x| *x > 0 && *x <= INT4_MAX)
}

fn plausible(year: i32) -> bool {
    (MIN_YEAR..=Utc::now().year() + 1).contains(&year)
}

fn parse_offset(v: Option<&str>) -> Option<FixedOffset> {
    let s = v?.trim_matches(|c| c == '\0' || c == ' ');
    let c = re!(r"^([+-])(\d{2}):(\d{2})$").captures(s)?;
    let secs = c[2].parse::<i32>().ok()? * 3600 + c[3].parse::<i32>().ok()? * 60;
    FixedOffset::east_opt(if &c[1] == "+" { secs } else { -secs })
}

/// 파이썬 datetime.replace(tzinfo=ZoneInfo) 처럼 벽시계 시각에 시간대를 붙인다 (모호하면 앞의 것, 없는 시각이면 바로 앞 오프셋)
pub fn localize(naive: &NaiveDateTime, tz: &Tz) -> DateTime<Utc> {
    use chrono::offset::LocalResult;
    match tz.from_local_datetime(naive) {
        LocalResult::Single(t) => t.with_timezone(&Utc),
        LocalResult::Ambiguous(a, _) => a.with_timezone(&Utc),
        LocalResult::None => {
            let before = tz.offset_from_utc_datetime(&(*naive - chrono::Duration::hours(3)));
            use chrono::Offset;
            let off = before.fix().local_minus_utc() as i64;
            Utc.from_utc_datetime(&(*naive - chrono::Duration::seconds(off)))
        }
    }
}

fn exif_datetime(value: Option<String>, offset: Option<&str>, default_tz: &Tz) -> Option<DateTime<Utc>> {
    let v = value?;
    let v = v.trim_matches(|c| c == '\0' || c == ' ');
    let naive = NaiveDateTime::parse_from_str(v, "%Y:%m:%d %H:%M:%S").ok()?;
    let (dt, year) = match parse_offset(offset) {
        Some(o) => {
            let t = o.from_local_datetime(&naive).single()?;
            (t.with_timezone(&Utc), naive.year())
        }
        None => (localize(&naive, default_tz), naive.year()),
    };
    plausible(year).then_some(dt)
}

pub fn tz_info(has_time: bool, offset: Option<&str>) -> (Option<String>, Option<i64>) {
    if !has_time {
        return (None, None);
    }
    match parse_offset(offset) {
        Some(o) => (Some("offset".into()), Some((o.local_minus_utc() / 60) as i64)),
        None => (Some("assumed".into()), None),
    }
}

// ---------------------------------------------------------------- EXIF
pub struct Ex(Option<exif::Exif>);

impl Ex {
    pub fn read(path: &Path) -> Ex {
        let Ok(f) = std::fs::File::open(path) else { return Ex(None) };
        Ex(exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).ok())
    }
    fn field(&self, tag: exif::Tag) -> Option<&exif::Field> {
        self.0.as_ref()?.get_field(tag, exif::In::PRIMARY)
    }
    /// 해석하지 않은 바이트 값 (MakerNote). Exif 하위 IFD 의 값이다.
    pub fn bytes(&self, tag: exif::Tag) -> Option<&[u8]> {
        match &self.field(tag)?.value {
            exif::Value::Undefined(v, _) => Some(v),
            _ => None,
        }
    }
    pub fn has(&self, tag: exif::Tag) -> bool {
        self.field(tag).is_some()
    }
    /// ASCII 값 (파이썬 PIL 처럼 latin-1 로 읽는다)
    pub fn s(&self, tag: exif::Tag) -> Option<String> {
        match &self.field(tag)?.value {
            exif::Value::Ascii(v) => {
                // PIL 은 끝의 NUL 하나만 지우고 전체를 돌려준다: 여기서는 조각을 NUL 로 다시 잇는다
                let joined: Vec<u8> = v.join(&0u8);
                Some(joined.iter().map(|&c| c as char).collect())
            }
            _ => None,
        }
    }
    pub fn int(&self, tag: exif::Tag) -> Option<i64> {
        let f = self.field(tag)?;
        match &f.value {
            exif::Value::Byte(v) => v.first().map(|x| *x as i64),
            exif::Value::Short(v) => v.first().map(|x| *x as i64),
            exif::Value::Long(v) => v.first().map(|x| *x as i64),
            exif::Value::SShort(v) => v.first().map(|x| *x as i64),
            exif::Value::SLong(v) => v.first().map(|x| *x as i64),
            exif::Value::Undefined(v, _) => v.first().map(|x| *x as i64),
            _ => None,
        }
    }
    pub fn floats(&self, tag: exif::Tag) -> Option<Vec<f64>> {
        let f = self.field(tag)?;
        Some(match &f.value {
            exif::Value::Rational(v) => v.iter().map(|r| r.num as f64 / r.denom as f64).collect(),
            exif::Value::SRational(v) => v.iter().map(|r| r.num as f64 / r.denom as f64).collect(),
            exif::Value::Short(v) => v.iter().map(|x| *x as f64).collect(),
            exif::Value::Long(v) => v.iter().map(|x| *x as f64).collect(),
            exif::Value::Float(v) => v.iter().map(|x| *x as f64).collect(),
            exif::Value::Double(v) => v.clone(),
            _ => return None,
        })
    }
    pub fn float(&self, tag: exif::Tag) -> Option<f64> {
        self.floats(tag)?.first().copied().filter(|f| f.is_finite())
    }
}

fn dms(values: Option<Vec<f64>>, r: Option<String>) -> Option<f64> {
    let v = values?;
    if v.len() != 3 {
        return None;
    }
    let deg = v[0] + v[1] / 60.0 + v[2] / 3600.0;
    if !deg.is_finite() {
        return None;
    }
    let r = r.map(|s| s.trim_end_matches('\0').to_string());
    Some(if matches!(r.as_deref(), Some("S") | Some("W")) { -deg } else { deg })
}

fn gps(ex: &Ex) -> (Option<f64>, Option<f64>) {
    let lat = dms(ex.floats(exif::Tag::GPSLatitude), ex.s(exif::Tag::GPSLatitudeRef));
    let lon = dms(ex.floats(exif::Tag::GPSLongitude), ex.s(exif::Tag::GPSLongitudeRef));
    match (lat, lon) {
        (Some(a), Some(o)) if a.abs() <= 90.0 && o.abs() <= 180.0 && !(a == 0.0 && o == 0.0) => (Some(a), Some(o)),
        _ => (None, None),
    }
}

/// GPSAltitude 와 GPSAltitudeRef. 참조가 1 이면 해수면 아래(음수)
pub fn altitude(ex: &Ex) -> (Option<f64>, Option<i64>) {
    let Some(v) = ex.float(exif::Tag::GPSAltitude) else { return (None, None) };
    if !(0.0..=100000.0).contains(&v) {
        return (None, None);
    }
    let r = ex.int(exif::Tag::GPSAltitudeRef).filter(|x| *x == 0 || *x == 1);
    let alt = if r == Some(1) { -v } else { v };
    if !(ALT_MIN..=ALT_MAX).contains(&alt) {
        return (None, r);
    }
    (Some(alt), r)
}

/// 이미 색인된 사진에서 고도·시간대 근거만 다시 읽는다 (보충용)
pub fn env_exif(path: &Path) -> Result<(Option<f64>, Option<i64>, Option<String>, Option<i64>), JobErr> {
    probe_image(path)?;
    let ex = Ex::read(path);
    let (alt, r) = altitude(&ex);
    let off = ex.s(exif::Tag::OffsetTimeOriginal);
    let has_time = exif_datetime(ex.s(exif::Tag::DateTimeOriginal).or_else(|| ex.s(exif::Tag::DateTimeDigitized)), off.as_deref(), &chrono_tz::UTC).is_some();
    let (tz, mins) = tz_info(has_time, off.as_deref());
    Ok((alt, r, tz, mins))
}

/// (가로, 세로, MIME, HEIF 인가). 열 수 없으면 Media 오류.
fn probe_image(path: &Path) -> Result<(u32, u32, Option<String>, bool), JobErr> {
    let mut head = [0u8; 64];
    let n = {
        use std::io::Read;
        let mut f = std::fs::File::open(path).map_err(io_err)?;
        let mut n = 0;
        while n < head.len() {
            match f.read(&mut head[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) => return Err(io_err(e)),
            }
        }
        n
    };
    let head = &head[..n];
    if crate::imaging::sniff(head) == crate::imaging::Format::Heif {
        let f = crate::heif::File::open(&path.to_string_lossy()).map_err(|_| media("OSError"))?;
        let (w, h) = f.size();
        let brand = if head.len() >= 12 { &head[8..12] } else { b"" };
        let mime = if brand == b"avif" || brand == b"avis" { "image/avif" } else { "image/heif" };
        return Ok((w, h, Some(mime.into()), true));
    }
    let r = image::ImageReader::open(path).map_err(io_err)?.with_guessed_format().map_err(io_err)?;
    let fmt = r.format();
    let mime = fmt.map(|f| match f {
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::WebP => "image/webp",
        image::ImageFormat::Bmp => "image/bmp",
        image::ImageFormat::Tiff => "image/tiff",
        _ => "application/octet-stream",
    });
    if fmt.is_none() {
        return Err(media("UnidentifiedImageError"));
    }
    let (w, h) = r.into_dimensions().map_err(|_| media("OSError"))?;
    Ok((w, h, mime.map(|m| m.to_string()), false))
}

fn io_err(e: std::io::Error) -> JobErr {
    match e.kind() {
        std::io::ErrorKind::NotFound => JobErr::Missing,
        std::io::ErrorKind::PermissionDenied => JobErr::Missing,
        _ => media("OSError"),
    }
}

/// 라이브 포토로 바꾼 사진은 파일에 Make=Apple 로 적혀 있다. 화면·카메라 필터는 원래 제조사로 둔다.
fn still_make(make: Option<String>, model: Option<String>, maker_note: Option<&[u8]>) -> Option<String> {
    if make.as_deref() == Some("Apple") {
        if let Some(m) = maker_note.and_then(crate::livemotion::original_make) {
            return Some(m);
        }
    }
    match (make.as_deref(), model.as_deref()) {
        (Some("Apple"), Some(m)) if crate::livemotion::is_galaxy_model(m) => Some("samsung".into()),
        _ => make,
    }
}

pub fn extract_image(path: &Path, default_tz: &Tz) -> Result<Meta, JobErr> {
    let (mut w, mut h, mime, is_heif) = probe_image(path)?;
    let ex = Ex::read(path);
    let mut orientation = ex.int(exif::Tag::Orientation).filter(|o| (1..=8).contains(o));
    if is_heif && orientation.is_some() {
        orientation = Some(1); // pillow_heif 는 방향을 픽셀에 적용하고 EXIF 방향을 1 로 바꾼다
    }
    if matches!(orientation, Some(5..=8)) {
        std::mem::swap(&mut w, &mut h);
    }
    let (lat, lon) = gps(&ex);
    let (alt, alt_ref) = if lat.is_some() { altitude(&ex) } else { (None, None) };
    let off = ex.s(exif::Tag::OffsetTimeOriginal);
    let raw_time = ex.s(exif::Tag::DateTimeOriginal).filter(|s| !s.is_empty()).or_else(|| ex.s(exif::Tag::DateTimeDigitized).filter(|s| !s.is_empty())).or_else(|| ex.s(exif::Tag::DateTime));
    let ctime = exif_datetime(raw_time, off.as_deref(), default_tz);
    let (tz, tz_min) = tz_info(ctime.is_some(), off.as_deref());
    Ok(Meta {
        mime_type: mime,
        width: int4(Some(w as i64)),
        height: int4(Some(h as i64)),
        orientation,
        capture_time: ctime,
        camera_make: still_make(text(ex.s(exif::Tag::Make)), text(ex.s(exif::Tag::Model)), ex.bytes(exif::Tag::MakerNote)),
        camera_model: text(ex.s(exif::Tag::Model)),
        lens_model: text(ex.s(exif::Tag::LensModel)),
        iso: int4(ex.int(exif::Tag::PhotographicSensitivity)),
        aperture: ex.float(exif::Tag::FNumber),
        shutter_speed: ex.float(exif::Tag::ExposureTime),
        focal_length: ex.float(exif::Tag::FocalLength),
        gps_latitude: lat,
        gps_longitude: lon,
        gps_altitude_m: alt,
        gps_altitude_ref: alt_ref,
        capture_tz: tz,
        capture_tz_min: tz_min,
        duration_seconds: None,
    })
}

fn video_mime(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    Some(
        match ext.as_str() {
            "mp4" => "video/mp4",
            "mov" => "video/quicktime",
            "m4v" => "video/x-m4v",
            "avi" => "video/x-msvideo",
            "mkv" => "video/x-matroska",
            "webm" => "video/webm",
            "3gp" => "video/3gpp",
            _ => return None,
        }
        .into(),
    )
}

/// 파이썬 datetime.fromisoformat 과 비슷하게 (Z, ±HH:MM, ±HHMM, 소수 초, 날짜만)
pub fn parse_iso(raw: &str) -> Option<(DateTime<Utc>, i32)> {
    let s = raw.trim();
    if let Some((dt, off, _)) = vmeta::parse_time(s) {
        let off = off.unwrap_or(0);
        let utc = Utc.from_utc_datetime(&(dt - chrono::Duration::seconds(off as i64)));
        return Some((utc, dt.year()));
    }
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some((t.with_timezone(&Utc), t.year()));
    }
    if let Ok(t) = DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f%z") {
        return Some((t.with_timezone(&Utc), t.year()));
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        let t = d.and_hms_opt(0, 0, 0)?;
        return Some((Utc.from_utc_datetime(&t), d.year()));
    }
    None
}

pub fn extract_video(path: &Path, timeout: f64) -> Result<Meta, JobErr> {
    let mut c = Command::new("ffprobe");
    c.args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-i"]);
    c.arg(path);
    let o = match crate::proc::run(c, Duration::from_secs_f64(timeout.max(0.1))) {
        Ok(o) => o,
        Err(crate::proc::ProcError::Timeout) => return Err(JobErr::Tool("TimeoutExpired".into())),
        Err(crate::proc::ProcError::Spawn(e)) if e.kind() == std::io::ErrorKind::NotFound => return Err(JobErr::Tool("FileNotFoundError".into())),
        Err(e) => return Err(JobErr::Tool(e.to_string())),
    };
    if o.code != 0 {
        return Err(media("ffprobe_failed"));
    }
    let info: J = serde_json::from_slice(&o.stdout).map_err(|_| media("ffprobe_bad_output"))?;
    let streams: Vec<&Map<String, J>> = info.get("streams").and_then(|s| s.as_array()).map(|a| a.iter().filter_map(|x| x.as_object()).collect()).unwrap_or_default();
    let video = streams.iter().find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("video"));
    let Some(video) = video else { return Err(media("no_video_stream")) };
    let (Some(mut w), Some(mut h)) = (vmeta::int(video.get("width")).filter(|x| *x != 0), vmeta::int(video.get("height")).filter(|x| *x != 0)) else {
        return Err(media("no_video_stream"));
    };
    let side: Vec<&Map<String, J>> = video.get("side_data_list").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_object()).collect()).unwrap_or_default();
    let mut rotation = side.iter().find(|sd| sd.contains_key("rotation")).map(|sd| sd["rotation"].clone());
    if rotation.as_ref().map(|r| r.is_null()).unwrap_or(true) {
        rotation = video.get("tags").and_then(|t| t.get("rotate")).cloned();
    }
    if let Some(rot) = vmeta::num(rotation.as_ref()) {
        if (rot.abs().trunc() as i64) % 180 == 90 {
            std::mem::swap(&mut w, &mut h);
        }
    }
    let empty = Map::new();
    let fmt = info.get("format").and_then(|f| f.as_object()).unwrap_or(&empty);
    let ftags = fmt.get("tags").and_then(|t| t.as_object());
    let mut raw: Option<String> = ftags.and_then(|t| t.get("creation_time")).and_then(|v| v.as_str()).map(|s| s.to_string());
    if raw.is_none() {
        raw = streams.iter().find_map(|s| s.get("tags").and_then(|t| t.get("creation_time")).and_then(|v| v.as_str()).map(|s| s.to_string()));
    }
    if raw.is_none() {
        raw = ftags.and_then(|t| t.iter().find(|(k, v)| k.to_lowercase() == "com.apple.quicktime.creationdate" && v.is_string()).map(|(_, v)| v.as_str().unwrap().to_string()));
    }
    let created = raw.and_then(|r| parse_iso(&r.replace('Z', "+00:00"))).filter(|(_, y)| plausible(*y)).map(|(t, _)| t);
    let loc = vmeta::location(&vmeta::lower(&vmeta::tags(fmt.get("tags"))));
    Ok(Meta {
        gps_latitude: loc["latitude"].as_f64(),
        gps_longitude: loc["longitude"].as_f64(),
        mime_type: video_mime(path),
        width: int4(Some(w)),
        height: int4(Some(h)),
        capture_time: created,
        capture_tz: created.map(|_| "utc".to_string()),
        duration_seconds: vmeta::num(fmt.get("duration")),
        ..Default::default()
    })
}

pub fn extract(path: &Path, kind: &str, default_tz: &Tz, ffprobe_timeout: f64) -> Result<Meta, JobErr> {
    match kind {
        "image" => extract_image(path, default_tz),
        "video" => extract_video(path, ffprobe_timeout),
        _ => Err(JobErr::Bad(kind.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        let t = exif_datetime(Some("2024:01:02 03:04:05".into()), Some("+09:00"), &chrono_tz::UTC).unwrap();
        assert_eq!(t.to_rfc3339(), "2024-01-01T18:04:05+00:00");
        let t = exif_datetime(Some("2024:01:02 03:04:05\0".into()), None, &chrono_tz::Asia::Seoul).unwrap();
        assert_eq!(t.to_rfc3339(), "2024-01-01T18:04:05+00:00");
        assert!(exif_datetime(Some("1970:01:01 00:00:00".into()), None, &chrono_tz::UTC).is_none());
        assert_eq!(tz_info(true, Some("-05:30")), (Some("offset".into()), Some(-330)));
        assert_eq!(text(Some("SM-G\0\0XYZ".into())).as_deref(), Some("SM-G"));
        assert_eq!(parse_iso("2024-03-01T10:00:00.000000+00:00").unwrap().0.to_rfc3339(), "2024-03-01T10:00:00+00:00");
    }
}
