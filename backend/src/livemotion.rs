//! 라이브 포토(iPhone: HEIC + MOV) <-> 모션 포토(Galaxy: 영상이 들어 있는 HEIC) 변환 (예전 app/livemotion.py).
//! 외부 도구는 ffmpeg 뿐이다 (영상은 다시 인코딩하지 않고 컨테이너만 바꾼다). 사진은 HEIF 상자를 직접 고쳐 쓴다.
use std::collections::HashMap;

#[derive(Debug)]
pub struct ConvertError(pub String);
impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for ConvertError {}

type R<T> = Result<T, ConvertError>;

fn ce<T>(m: &str) -> R<T> {
    Err(ConvertError(m.to_string()))
}

fn be32(b: &[u8], o: usize) -> R<u32> {
    b.get(o..o + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap())).ok_or_else(|| ConvertError("짧은 데이터".into()))
}
fn be16(b: &[u8], o: usize) -> R<u16> {
    b.get(o..o + 2).map(|s| u16::from_be_bytes(s.try_into().unwrap())).ok_or_else(|| ConvertError("짧은 데이터".into()))
}
fn be64(b: &[u8], o: usize) -> R<u64> {
    b.get(o..o + 8).map(|s| u64::from_be_bytes(s.try_into().unwrap())).ok_or_else(|| ConvertError("짧은 데이터".into()))
}
fn byte(b: &[u8], o: usize) -> R<u8> {
    b.get(o).copied().ok_or_else(|| ConvertError("짧은 데이터".into()))
}
fn u32b(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

// ---------------------------------------------------------------- ISOBMFF 상자

#[derive(Clone, Debug)]
pub struct BoxInfo {
    pub typ: String,
    pub off: usize,
    pub size: usize,
    pub hdr: usize,
}

pub fn parse_boxes(b: &[u8], start: usize, end: Option<usize>) -> R<Vec<BoxInfo>> {
    let e = end.unwrap_or(b.len()).min(b.len());
    let mut o = start;
    let mut out = Vec::new();
    while o + 8 <= e {
        let mut size = be32(b, o)? as u64;
        let typ: String = b[o + 4..o + 8].iter().map(|c| *c as char).collect();
        let mut hdr = 8usize;
        if size == 1 {
            size = be64(b, o + 8)?;
            hdr = 16;
        } else if size == 0 {
            size = (e - o) as u64;
        }
        if size < hdr as u64 || o as u64 + size > e as u64 {
            return ce("상자 크기가 이상해요");
        }
        out.push(BoxInfo { typ, off: o, size: size as usize, hdr });
        o += size as usize;
    }
    Ok(out)
}

pub fn mkbox(typ: &str, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 8);
    v.extend_from_slice(&u32b(payload.len() as u32 + 8));
    v.extend(typ.chars().map(|c| c as u8));
    v.extend_from_slice(payload);
    v
}

pub struct Meta<'a> {
    pub b: &'a [u8],
    pub children: Vec<BoxInfo>,
    pub by: HashMap<String, BoxInfo>,
}

#[derive(Clone, Debug)]
pub struct InfeItem {
    pub id: u32,
    pub typ: String,
    pub content_type: Option<String>,
}

#[derive(Clone, Debug)]
pub struct IlocItem {
    pub id: u32,
    pub cm: u16,
    pub base_pos: usize,
    pub base: u64,
    /// (오프셋 필드 위치, 오프셋, 길이)
    pub ext: Vec<(usize, u64, u64)>,
}

pub struct Iloc {
    pub ver: u8,
    pub osz: usize,
    pub lsz: usize,
    pub bsz: usize,
    pub isz: usize,
    pub items: Vec<IlocItem>,
}

impl<'a> Meta<'a> {
    pub fn new(b: &'a [u8], bx: &BoxInfo) -> R<Self> {
        let children = parse_boxes(b, bx.off + bx.hdr + 4, Some(bx.off + bx.size))?;
        let mut by = HashMap::new();
        for c in &children {
            by.insert(c.typ.clone(), c.clone());
        }
        Ok(Meta { b, children, by })
    }

    fn get(&self, t: &str) -> R<&BoxInfo> {
        self.by.get(t).ok_or_else(|| ConvertError(format!("{t} 없음")))
    }

    pub fn infe(&self) -> R<Vec<InfeItem>> {
        let bx = self.get("iinf")?;
        let (o, s, h) = (bx.off, bx.size, bx.hdr);
        let ver = byte(self.b, o + h)?;
        let p = o + h + 4 + if ver == 0 { 2 } else { 4 };
        let mut items = Vec::new();
        for c in parse_boxes(self.b, p, Some(o + s))? {
            if c.typ != "infe" {
                continue;
            }
            let v = byte(self.b, c.off + c.hdr)?;
            let mut q = c.off + c.hdr + 4;
            if v >= 2 {
                let iid = if v == 2 { be16(self.b, q)? as u32 } else { be32(self.b, q)? };
                q += if v == 2 { 2 } else { 4 };
                q += 2;
                let typ: String = self.b.get(q..q + 4).unwrap_or(&[]).iter().map(|c| *c as char).collect();
                q += 4;
                let mut ct = None;
                if typ == "mime" {
                    if let Some(z) = self.b[q..].iter().position(|c| *c == 0) {
                        ct = Some(self.b[q..q + z].iter().map(|c| *c as char).collect());
                    }
                }
                items.push(InfeItem { id: iid, typ, content_type: ct });
            }
        }
        Ok(items)
    }

    pub fn iloc(&self) -> R<Iloc> {
        let bx = self.get("iloc")?;
        let b = self.b;
        let (o, h) = (bx.off, bx.hdr);
        let ver = byte(b, o + h)?;
        let mut p = o + h + 4;
        let (a, c) = (byte(b, p)?, byte(b, p + 1)?);
        let (osz, lsz, bsz, isz) = ((a >> 4) as usize, (a & 15) as usize, (c >> 4) as usize, (c & 15) as usize);
        p += 2;
        let n = if ver < 2 {
            let v = be16(b, p)? as usize;
            p += 2;
            v
        } else {
            let v = be32(b, p)? as usize;
            p += 4;
            v
        };
        let rd = |sz: usize, pos: usize| -> R<u64> {
            if sz == 0 {
                return Ok(0);
            }
            let s = b.get(pos..pos + sz).ok_or_else(|| ConvertError("짧은 데이터".into()))?;
            Ok(s.iter().fold(0u64, |acc, x| (acc << 8) | *x as u64))
        };
        let mut items = Vec::new();
        for _ in 0..n {
            let iid = if ver < 2 {
                let v = be16(b, p)? as u32;
                p += 2;
                v
            } else {
                let v = be32(b, p)?;
                p += 4;
                v
            };
            let mut cm = 0;
            if ver == 1 || ver == 2 {
                cm = be16(b, p)? & 15;
                p += 2;
            }
            p += 2;
            let base_pos = p;
            let base = rd(bsz, p)?;
            p += bsz;
            let ec = be16(b, p)?;
            p += 2;
            let mut ext = Vec::new();
            for _ in 0..ec {
                if (ver == 1 || ver == 2) && isz > 0 {
                    p += isz;
                }
                let eo_pos = p;
                let eo = rd(osz, p)?;
                p += osz;
                let el = rd(lsz, p)?;
                p += lsz;
                ext.push((eo_pos, eo, el));
            }
            items.push(IlocItem { id: iid, cm, base_pos, base, ext });
        }
        Ok(Iloc { ver, osz, lsz, bsz, isz, items })
    }
}

pub fn item_bytes(b: &[u8], it: &IlocItem) -> Vec<u8> {
    let mut out = Vec::new();
    for (_, eo, el) in &it.ext {
        let s = (eo + it.base) as usize;
        let e = (s + *el as usize).min(b.len());
        if s < e {
            out.extend_from_slice(&b[s..e]);
        }
    }
    out
}

fn wr(buf: &mut [u8], pos: usize, sz: usize, val: u64) -> R<()> {
    if sz == 0 {
        return Ok(());
    }
    if sz < 8 && val >= 1u64 << (8 * sz) {
        return ce("오프셋이 필드 크기를 넘어요");
    }
    let bytes = val.to_be_bytes();
    buf[pos..pos + sz].copy_from_slice(&bytes[8 - sz..]);
    Ok(())
}

// ---------------------------------------------------------------- 갤럭시 모션 포토 읽기

/// (사진 바이트(영상 꼬리 제외), mp4 바이트) 또는 None
pub fn read_galaxy(b: &[u8]) -> R<Option<(Vec<u8>, Vec<u8>)>> {
    let tops = parse_boxes(b, 0, None)?;
    let Some(mp) = tops.iter().find(|t| t.typ == "mpvd") else { return Ok(None) };
    let mp4 = b[mp.off + mp.hdr..mp.off + mp.size].to_vec();
    if mp4.get(4..8) != Some(b"ftyp") {
        return ce("mpvd 안이 MP4 가 아니에요");
    }
    let mut cut = mp.off;
    for t in &tops {
        if t.typ == "free" && t.off + t.size == mp.off {
            cut = t.off;
        }
    }
    Ok(Some((b[..cut].to_vec(), mp4)))
}

// ---------------------------------------------------------------- ffmpeg

pub(crate) fn ffmpeg(args: &[String], timeout_s: u64) -> R<()> {
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]).args(args);
    match crate::proc::run(cmd, std::time::Duration::from_secs(timeout_s)) {
        Err(crate::proc::ProcError::Timeout) => ce("ffmpeg 시간 초과"),
        Err(crate::proc::ProcError::Busy) => ce("ffmpeg 가 다른 작업으로 바빠요. 잠시 뒤 다시 해 주세요"),
        Err(crate::proc::ProcError::Spawn(e)) => Err(ConvertError(format!("ffmpeg: {e}"))),
        Ok(out) => {
            if out.code != 0 {
                let s = String::from_utf8_lossy(&out.stderr);
                let tail: String = s.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
                return Err(ConvertError(format!("ffmpeg: {tail}")));
            }
            Ok(())
        }
    }
}

fn probe_tags(path: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut cmd = std::process::Command::new("ffprobe");
    cmd.args(["-v", "error", "-print_format", "json", "-show_entries", "format_tags", path]);
    match crate::proc::run(cmd, std::time::Duration::from_secs(30)) {
        Ok(out) => serde_json::from_slice::<serde_json::Value>(&out.stdout)
            .ok()
            .and_then(|v| v.get("format")?.get("tags")?.as_object().cloned())
            .unwrap_or_default(),
        Err(_) => Default::default(),
    }
}

// ---------------------------------------------------------------- 사진 Exif 정보

#[derive(Default, Clone, Debug)]
pub struct ExifInfo {
    pub make: String,
    pub model: String,
    pub software: String,
    pub datetime: Option<String>,
    pub offset: String,
    pub gps: Option<(f64, f64, Option<f64>)>,
    pub ok: bool,
}

/// 한 덩어리로 놓인 Exif 항목의 TIFF 부분 위치
fn exif_tiff_range(heic: &[u8]) -> Option<std::ops::Range<usize>> {
    let tops = parse_boxes(heic, 0, None).ok()?;
    let m = Meta::new(heic, tops.iter().find(|t| t.typ == "meta")?).ok()?;
    let id = m.infe().ok()?.into_iter().find(|x| x.typ == "Exif")?.id;
    let it = m.iloc().ok()?.items.into_iter().find(|x| x.id == id)?;
    let (0, [(_, off, len)]) = (it.cm, it.ext.as_slice()) else { return None };
    let start = usize::try_from(it.base + off).ok()?;
    let end = start.checked_add(*len as usize)?.min(heic.len());
    let tiff = start + 4 + be32(heic, start).ok()? as usize;
    (tiff < end).then_some(tiff..end)
}

pub(crate) fn heic_exif_tiff(heic: &[u8]) -> R<Vec<u8>> {
    if is_jpeg(heic) {
        let seg = jpeg_segment(heic, 0xE1, b"Exif\0\0").ok_or_else(|| ConvertError("Exif 없음".into()))?;
        return Ok(heic[seg.start + 10..seg.end].to_vec());
    }
    let tops = parse_boxes(heic, 0, None)?;
    let mt = tops.iter().find(|t| t.typ == "meta").ok_or_else(|| ConvertError("meta 없음".into()))?;
    let m = Meta::new(heic, mt)?;
    let ex_id = m.infe()?.into_iter().find(|x| x.typ == "Exif").ok_or_else(|| ConvertError("Exif 없음".into()))?.id;
    let loc = m.iloc()?;
    let it = loc.items.iter().find(|x| x.id == ex_id).ok_or_else(|| ConvertError("Exif 위치 없음".into()))?;
    let raw = item_bytes(heic, it);
    let toff = be32(&raw, 0)? as usize;
    raw.get(4 + toff..).map(|s| s.to_vec()).ok_or_else(|| ConvertError("Exif 짧음".into()))
}

pub fn exif_info(heic: &[u8]) -> ExifInfo {
    let mut info = ExifInfo::default();
    let Ok(tiff) = heic_exif_tiff(heic) else { return info };
    let Ok(ex) = exif::Reader::new().read_raw(tiff) else { return info };
    info.ok = true;
    let ascii = |tag: exif::Tag, ifd: exif::In| -> Option<String> {
        let f = ex.get_field(tag, ifd)?;
        match &f.value {
            exif::Value::Ascii(v) => v.first().map(|s| String::from_utf8_lossy(s).into_owned()),
            _ => None,
        }
    };
    let clean = |s: Option<String>| s.unwrap_or_default().trim_matches(|c| c == '\0' || c == ' ').to_string();
    info.make = clean(ascii(exif::Tag::Make, exif::In::PRIMARY));
    info.model = clean(ascii(exif::Tag::Model, exif::In::PRIMARY));
    info.software = clean(ascii(exif::Tag::Software, exif::In::PRIMARY));
    let dt = ascii(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .filter(|s| !s.is_empty())
        .or_else(|| ascii(exif::Tag::DateTime, exif::In::PRIMARY).filter(|s| !s.is_empty()));
    let off = ascii(exif::Tag::OffsetTimeOriginal, exif::In::PRIMARY)
        .filter(|s| !s.is_empty())
        .or_else(|| ascii(exif::Tag::OffsetTime, exif::In::PRIMARY).filter(|s| !s.is_empty()))
        .unwrap_or_default();
    if let Some(dt) = dt {
        info.datetime = Some(py_replace_n(&dt, ":", "-", 2).replace(' ', "T"));
        info.offset = off.replace(':', "");
    }
    let rat3 = |tag: exif::Tag| -> Option<f64> {
        let f = ex.get_field(tag, exif::In::PRIMARY)?;
        match &f.value {
            exif::Value::Rational(v) if v.len() >= 3 => Some(v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0),
            _ => None,
        }
    };
    let refc = |tag: exif::Tag| -> Option<String> {
        let f = ex.get_field(tag, exif::In::PRIMARY)?;
        match &f.value {
            exif::Value::Ascii(v) => v.first().map(|s| String::from_utf8_lossy(s).into_owned()),
            _ => None,
        }
    };
    if let (Some(lat), Some(lon)) = (rat3(exif::Tag::GPSLatitude), rat3(exif::Tag::GPSLongitude)) {
        let lat = lat * if refc(exif::Tag::GPSLatitudeRef).as_deref() == Some("S") { -1.0 } else { 1.0 };
        let lon = lon * if refc(exif::Tag::GPSLongitudeRef).as_deref() == Some("W") { -1.0 } else { 1.0 };
        let alt = ex.get_field(exif::Tag::GPSAltitude, exif::In::PRIMARY).and_then(|f| match &f.value {
            exif::Value::Rational(v) if !v.is_empty() => Some(v[0].to_f64()),
            _ => None,
        });
        let alt_ref = ex.get_field(exif::Tag::GPSAltitudeRef, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0));
        let alt = alt.map(|a| a * if alt_ref == Some(1) { -1.0 } else { 1.0 });
        info.gps = Some((lat, lon, alt));
    }
    info
}

fn py_replace_n(s: &str, from: &str, to: &str, n: usize) -> String {
    let mut out = String::new();
    let mut rest = s;
    let mut k = 0;
    while k < n {
        match rest.find(from) {
            Some(i) => {
                out.push_str(&rest[..i]);
                out.push_str(to);
                rest = &rest[i + from.len()..];
                k += 1;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

pub fn iso6709(gps: (f64, f64, Option<f64>)) -> String {
    let (lat, lon, alt) = gps;
    let mut s = format!("{}{}", py_signed(lat, 8, 4), py_signed(lon, 9, 4));
    if let Some(a) = alt {
        s.push_str(&format!("{}{:.3}", if a >= 0.0 { "+" } else { "-" }, a.abs()));
    }
    s + "/"
}

/// 파이썬 f"{v:+0W.Pf}"
fn py_signed(v: f64, width: usize, prec: usize) -> String {
    let sign = if v < 0.0 { '-' } else { '+' };
    let body = format!("{:.*}", prec, v.abs());
    let pad = width.saturating_sub(body.len() + 1);
    format!("{sign}{}{body}", "0".repeat(pad))
}

fn utc_creation(info: &ExifInfo) -> Option<String> {
    let d = chrono::NaiveDateTime::parse_from_str(info.datetime.as_ref()?, "%Y-%m-%dT%H:%M:%S").ok()?;
    let o = &info.offset;
    if o.len() >= 5 && (o.starts_with('+') || o.starts_with('-')) {
        let h: i64 = o[1..3].parse().ok()?;
        let m: i64 = o[3..5].parse().ok()?;
        let sign = if o.starts_with('+') { 1 } else { -1 };
        let d = d - chrono::Duration::minutes(sign * (h * 60 + m));
        return Some(d.format("%Y-%m-%dT%H:%M:%S.000000Z").to_string());
    }
    None
}

fn meta_args(info: &ExifInfo, apple: bool) -> Vec<String> {
    let mut a = Vec::new();
    if let Some(cu) = utc_creation(info) {
        a.push("-metadata".into());
        a.push(format!("creation_time={cu}"));
    }
    if let Some(g) = info.gps {
        let loc = iso6709(g);
        a.push("-metadata".into());
        a.push(format!("location={loc}"));
        if apple {
            a.push("-metadata".into());
            a.push(format!("com.apple.quicktime.location.ISO6709={loc}"));
        }
    }
    if apple {
        if let Some(dt) = &info.datetime {
            a.push("-metadata".into());
            a.push(format!("com.apple.quicktime.creationdate={dt}{}", info.offset));
        }
        for (k, v) in [("make", &info.make), ("model", &info.model), ("software", &info.software)] {
            if !v.is_empty() {
                a.push("-metadata".into());
                a.push(format!("com.apple.quicktime.{k}={v}"));
            }
        }
    }
    a
}

pub(crate) fn tmpdir() -> R<tempfile::TempDir> {
    tempfile::tempdir().map_err(|e| ConvertError(format!("임시 폴더: {e}")))
}

/// HEVC 영상에만 hvc1 표시를 붙인다 (아이폰은 hev1 을 못 튼다). H.264 에 붙이면 ffmpeg 가 실패한다.
/// "-i <입력>" 바로 뒤에 넣어도 출력 선택 항목이 된다.
fn hevc_tag(args: &mut Vec<String>, video: &[u8]) {
    if find_bytes(video, b"hvcC").is_some() {
        args.splice(2..2, ["-tag:v".to_string(), "hvc1".to_string()]);
    }
}

/// 모션 포토 MP4 -> 아이폰 라이브 포토 MOV
pub fn mp4_to_mov(mp4: &[u8], ident: &str, info: &ExifInfo, still_us: Option<i64>) -> R<Vec<u8>> {
    let d = tmpdir()?;
    let a = d.path().join("a.mp4");
    let o = d.path().join("o.mov");
    std::fs::write(&a, mp4).map_err(|e| ConvertError(e.to_string()))?;
    let mut args: Vec<String> = [
        "-i",
        a.to_str().unwrap(),
        "-map",
        "0:v:0",
        "-map",
        "0:a?",
        "-c",
        "copy",
        "-f",
        "mov",
        "-movflags",
        "use_metadata_tags",
        "-metadata",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    hevc_tag(&mut args, mp4);
    args.push(format!("com.apple.quicktime.content.identifier={ident}"));
    for m in [
        "com.apple.quicktime.live-photo.auto=1",
        "com.apple.quicktime.full-frame-rate-playback-intent=0",
        "com.apple.quicktime.live-photo.vitality-score=0.94",
        "com.apple.quicktime.live-photo.vitality-scoring-version=0",
    ] {
        args.push("-metadata".into());
        args.push(m.into());
    }
    args.extend(meta_args(info, true));
    args.push(o.to_str().unwrap().into());
    ffmpeg(&args, 120)?;
    let mov = std::fs::read(&o).map_err(|e| ConvertError(e.to_string()))?;
    let still = match still_us {
        Some(s) => s,
        None => duration_us(mp4)? / 2,
    };
    add_still_image_time(&meta_to_moov(&mov)?, still)
}

pub fn duration_us(mp4: &[u8]) -> R<i64> {
    let tops = parse_boxes(mp4, 0, None)?;
    let Some(mo) = tops.iter().find(|t| t.typ == "moov") else { return Ok(0) };
    for c in parse_boxes(mp4, mo.off + mo.hdr, Some(mo.off + mo.size))? {
        if c.typ == "mvhd" {
            let ts = be32(mp4, c.off + c.hdr + 12)? as i64;
            let du = be32(mp4, c.off + c.hdr + 16)? as i64;
            return Ok(if ts > 0 { (du as f64 * 1_000_000.0 / ts as f64) as i64 } else { 0 });
        }
    }
    Ok(0)
}

pub fn mov_to_mp4(mov: &[u8], info: &ExifInfo) -> R<Vec<u8>> {
    let d = tmpdir()?;
    let a = d.path().join("a.mov");
    let o = d.path().join("o.mp4");
    std::fs::write(&a, mov).map_err(|e| ConvertError(e.to_string()))?;
    let tags = probe_tags(a.to_str().unwrap());
    let mut info = info.clone();
    if info.gps.is_none() {
        let loc = tags.get("com.apple.quicktime.location.ISO6709").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(c) = re!(r"^([+-]\d+\.?\d*)([+-]\d+\.?\d*)([+-]\d+\.?\d*)?").captures(loc) {
            let lat: f64 = c[1].parse().unwrap_or(0.0);
            let lon: f64 = c[2].parse().unwrap_or(0.0);
            let alt = c.get(3).and_then(|m| m.as_str().parse().ok());
            info.gps = Some((lat, lon, alt));
        }
    }
    let mut args: Vec<String> = [
        "-i",
        a.to_str().unwrap(),
        "-map",
        "0:v:0",
        "-map",
        "0:a?",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        "-brand",
        "mp42",
        "-movflags",
        "+use_metadata_tags",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    hevc_tag(&mut args, mov);
    args.extend(meta_args(&info, false));
    args.extend(["-f".to_string(), "mp4".to_string(), o.to_str().unwrap().to_string()]);
    ffmpeg(&args, 120)?;
    std::fs::read(&o).map_err(|e| ConvertError(e.to_string()))
}

// ---------------------------------------------------------------- 대표 사진 시점 트랙

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    let mut v = Vec::new();
    for p in parts {
        v.extend_from_slice(p);
    }
    v
}

/// ffmpeg 는 키 정보를 moov/udta/meta 에 쓴다. 아이폰 원본처럼 moov/meta 로 옮긴다
/// (Synology Photos 는 udta 안의 것을 라이브 포토 정보로 보지 않았다). moov 가 끝에 있어 영상 위치는 그대로다.
fn meta_to_moov(mov: &[u8]) -> R<Vec<u8>> {
    let tops = parse_boxes(mov, 0, None)?;
    let Some(moov) = tops.last().filter(|t| t.typ == "moov") else { return ce("moov 가 끝에 없어요") };
    let (mut meta, mut rest) = (Vec::new(), Vec::new());
    for k in parse_boxes(mov, moov.off + moov.hdr, Some(moov.off + moov.size))? {
        if k.typ != "udta" {
            rest.extend_from_slice(&mov[k.off..k.off + k.size]);
            continue;
        }
        let mut udta = Vec::new();
        for u in parse_boxes(mov, k.off + k.hdr, Some(k.off + k.size))? {
            let body = &mov[u.off + u.hdr..u.off + u.size];
            // MP4 식 meta 는 앞에 버전·플래그 4바이트가 있다. QuickTime 식에는 없다.
            if u.typ == "meta" && body.starts_with(&[0; 4]) {
                meta = mkbox("meta", &body[4..]);
            } else {
                udta.extend_from_slice(&mov[u.off..u.off + u.size]);
            }
        }
        rest.extend_from_slice(&mkbox("udta", &udta));
    }
    if meta.is_empty() {
        return ce("MOV 에 키 정보가 없어요");
    }
    // mvhd 바로 뒤
    let first = parse_boxes(&rest, 0, None)?.first().map_or(0, |b| b.size);
    let body = cat(&[&rest[..first], &meta, &rest[first..]]);
    Ok(cat(&[&mov[..moov.off], &mkbox("moov", &body)]))
}

pub fn add_still_image_time(mov: &[u8], still_us: i64) -> R<Vec<u8>> {
    let tops = parse_boxes(mov, 0, None)?;
    let last = tops.last().ok_or_else(|| ConvertError("moov 가 끝에 없어요".into()))?;
    if last.typ != "moov" {
        return ce("moov 가 끝에 없어요");
    }
    let (mo, ms, mh) = (last.off, last.size, last.hdr);
    let kids = parse_boxes(mov, mo + mh, Some(mo + ms))?;
    let mvhd = kids.iter().find(|k| k.typ == "mvhd").ok_or_else(|| ConvertError("mvhd 없음".into()))?.clone();
    let mut mv = mov[mvhd.off..mvhd.off + mvhd.size].to_vec();
    if mv[8] != 0 {
        return ce("mvhd 버전 미지원");
    }
    let mts = be32(&mv, 20)? as i64;
    let mdur = be32(&mv, 24)? as i64;
    let n = mv.len();
    let next_id = be32(&mv, n - 4)?;
    let mut vid: u32 = 1;
    for k in &kids {
        if k.typ == "trak" {
            let tk = parse_boxes(mov, k.off + k.hdr, Some(k.off + k.size))?;
            let td = tk.iter().find(|x| x.typ == "tkhd").ok_or_else(|| ConvertError("tkhd 없음".into()))?;
            let hd = find_bytes(&mov[k.off..k.off + k.size], b"hdlr").map(|i| i + k.off);
            if let Some(hd) = hd {
                if mov.get(hd + 12..hd + 16) == Some(b"vide") {
                    vid = be32(mov, td.off + 20)?;
                    break;
                }
            }
        }
    }
    mv[n - 4..].copy_from_slice(&u32b(next_id + 1));
    let tid = next_id;
    let at = ((still_us as f64 * mts as f64 / 1_000_000.0) as i64).max(0).min((mdur - 1).max(0)) as u32;
    let mut tk = Vec::new();
    tk.extend_from_slice(&0x0fu32.to_be_bytes());
    tk.extend_from_slice(&[0u8; 8]);
    tk.extend_from_slice(&u32b(tid));
    tk.extend_from_slice(&u32b(0));
    tk.extend_from_slice(&u32b(mdur as u32));
    tk.extend_from_slice(&[0u8; 16]);
    for v in [0x10000u32, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000] {
        tk.extend_from_slice(&v.to_be_bytes());
    }
    tk.extend_from_slice(&u32b(0));
    tk.extend_from_slice(&u32b(0));
    let tkhd = mkbox("tkhd", &tk);
    let elst = mkbox(
        "elst",
        &cat(&[&u32b(0), &u32b(2), &u32b(at), &(-1i32).to_be_bytes(), &u32b(0x10000), &u32b(1), &u32b(0), &u32b(0x10000)]),
    );
    let edts = mkbox("edts", &elst);
    let tref = mkbox("tref", &mkbox("cdsc", &u32b(vid)));
    let mdhd = mkbox("mdhd", &cat(&[&u32b(0), &[0u8; 8], &u32b(600), &u32b(1), &0x55C4u16.to_be_bytes(), &0u16.to_be_bytes()]));
    let hdlr1 = mkbox("hdlr", &cat(&[&u32b(0), b"mhlr", b"meta", b"appl", &u32b(1), &u32b(0), b"\x13Core Media Metadata"]));
    let gmhd = mkbox(
        "gmhd",
        &mkbox(
            "gmin",
            &cat(&[&u32b(0), &0x40u16.to_be_bytes(), &0x8000u16.to_be_bytes(), &0x8000u16.to_be_bytes(), &0x8000u16.to_be_bytes(), &u32b(0)]),
        ),
    );
    let hdlr2 = mkbox("hdlr", &cat(&[&u32b(0), b"dhlr", b"alis", b"appl", &u32b(0), &u32b(0), b"\x17Core Media Data Handler"]));
    let dinf = mkbox("dinf", &mkbox("dref", &cat(&[&u32b(0), &u32b(1), &mkbox("alis", &u32b(1))])));
    let key = b"com.apple.quicktime.still-image-time";
    let entry = cat(&[&u32b(1), &mkbox("keyd", &cat(&[b"mdta", key])), &mkbox("dtyp", &cat(&[&u32b(0), &u32b(0x41)]))]);
    let keys = mkbox("keys", &cat(&[&u32b(entry.len() as u32 + 4), &entry]));
    let stsd = mkbox("stsd", &cat(&[&u32b(0), &u32b(1), &mkbox("mebx", &cat(&[&[0u8; 6], &1u16.to_be_bytes(), &keys]))]));
    let sample = cat(&[&u32b(9), &u32b(1), b"\xff"]);
    let stts = mkbox("stts", &cat(&[&u32b(0), &u32b(1), &u32b(1), &u32b(1)]));
    let stsc = mkbox("stsc", &cat(&[&u32b(0), &u32b(1), &u32b(1), &u32b(1), &u32b(1)]));
    let stsz = mkbox("stsz", &cat(&[&u32b(0), &u32b(0), &u32b(1), &u32b(sample.len() as u32)]));
    let trak = |stco_off: u32| -> Vec<u8> {
        let stco = mkbox("stco", &cat(&[&u32b(0), &u32b(1), &u32b(stco_off)]));
        let stbl = mkbox("stbl", &cat(&[&stsd, &stts, &stsc, &stsz, &stco]));
        let minf = mkbox("minf", &cat(&[&gmhd, &hdlr2, &dinf, &stbl]));
        mkbox("trak", &cat(&[&tkhd, &edts, &tref, &mkbox("mdia", &cat(&[&mdhd, &hdlr1, &minf]))]))
    };
    let body = cat(&[&mov[mo + mh..mvhd.off], &mv, &mov[mvhd.off + mvhd.size..mo + ms]]);
    let size = mo + 8 + body.len() + trak(0).len();
    let new_moov = mkbox("moov", &cat(&[&body, &trak((size + 8) as u32)]));
    Ok(cat(&[&mov[..mo], &new_moov, &mkbox("mdat", &sample)]))
}

/// 아이폰 MOV 의 `com.apple.quicktime.still-image-time` 타임드 메타데이터(mebx 트랙)가 가리키는 대표 장면 시각(us).
/// 이 트랙의 한 샘플이 시작하는 시각이 곧 키 사진 시각이고, 그 시작은 트랙 앞의 빈 편집(elst, media_time -1)의 길이(영상 시간 단위)로 적힌다
/// ([`add_still_image_time`] 이 쓰는 모양과 같다). 트랙이 없거나 읽을 수 없으면 None
pub fn still_image_time_us(mov: &[u8]) -> Option<i64> {
    let tops = parse_boxes(mov, 0, None).ok()?;
    let moov = tops.iter().find(|b| b.typ == "moov")?;
    let kids = parse_boxes(mov, moov.off + moov.hdr, Some(moov.off + moov.size)).ok()?;
    let mvhd = kids.iter().find(|k| k.typ == "mvhd")?;
    if *mov.get(mvhd.off + 8)? != 0 {
        return None;
    }
    let mts = be32(mov, mvhd.off + 20).ok()? as i64;
    if mts == 0 {
        return None;
    }
    for k in kids.iter().filter(|k| k.typ == "trak") {
        if find_bytes(&mov[k.off..k.off + k.size], b"com.apple.quicktime.still-image-time").is_none() {
            continue;
        }
        let tk = parse_boxes(mov, k.off + k.hdr, Some(k.off + k.size)).ok()?;
        let edts = tk.iter().find(|x| x.typ == "edts")?;
        let ek = parse_boxes(mov, edts.off + edts.hdr, Some(edts.off + edts.size)).ok()?;
        let elst = ek.iter().find(|x| x.typ == "elst")?;
        let p = elst.off + elst.hdr;
        if *mov.get(p)? != 0 {
            return None; // 64비트 편집은 지원하지 않는다
        }
        let n = be32(mov, p + 4).ok()? as usize;
        let mut ticks = 0i64;
        for i in 0..n.min(8) {
            let e = p + 8 + 12 * i;
            let (dur, mt) = (be32(mov, e).ok()? as i64, be32(mov, e + 4).ok()? as i32);
            if mt != -1 {
                break;
            }
            ticks += dur;
        }
        return Some(ticks * 1_000_000 / mts);
    }
    None
}

fn find_bytes(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}
fn rfind_bytes(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).rposition(|w| w == n)
}

pub fn samsungize_mp4(mp4: &[u8], model: &str) -> R<Vec<u8>> {
    let tops = parse_boxes(mp4, 0, None)?;
    let last = tops.last().ok_or_else(|| ConvertError("moov 가 끝에 없어요".into()))?;
    if last.typ != "moov" {
        return ce("moov 가 끝에 없어요");
    }
    let (mo, ms, mh) = (last.off, last.size, last.hdr);
    let kids = parse_boxes(mp4, mo + mh, Some(mo + ms))?;
    let mut smta = vec![0u8; 4];
    smta.extend_from_slice(&u32b(8 + model.len() as u32));
    smta.extend_from_slice(b"mdln");
    smta.extend_from_slice(model.as_bytes());
    let extra = cat(&[&mkbox("SDLN", b"SEQ_PLAY"), &mkbox("smrd", b"TRUEBLUE"), &mkbox("smta", &smta)]);
    let body = if let Some(u) = kids.iter().find(|k| k.typ == "udta") {
        let new_udta = mkbox("udta", &cat(&[&extra, &mp4[u.off + u.hdr..u.off + u.size]]));
        cat(&[&mp4[mo + mh..u.off], &new_udta, &mp4[u.off + u.size..mo + ms]])
    } else {
        cat(&[&mp4[mo + mh..mo + ms], &mkbox("udta", &extra)])
    };
    Ok(cat(&[&mp4[..mo], &mkbox("moov", &body)]))
}

// ---------------------------------------------------------------- 갤럭시 -> 아이폰

pub(crate) fn tiff_set_apple_makernote(tiff: &[u8], ident: &str) -> R<Vec<u8>> {
    let big = match tiff.get(..2) {
        Some(b"MM") => true,
        Some(b"II") => false,
        _ => return ce("Exif 가 TIFF 가 아니에요"),
    };
    let r16 = |o: usize| -> R<u16> {
        let s = tiff.get(o..o + 2).ok_or_else(|| ConvertError("짧은 데이터".into()))?;
        Ok(if big { u16::from_be_bytes([s[0], s[1]]) } else { u16::from_le_bytes([s[0], s[1]]) })
    };
    let r32 = |o: usize| -> R<u32> {
        let s = tiff.get(o..o + 4).ok_or_else(|| ConvertError("짧은 데이터".into()))?;
        let a: [u8; 4] = s.try_into().unwrap();
        Ok(if big { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) })
    };
    let w16 = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let w32 = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let ifd0 = r32(4)? as usize;
    let n = r16(ifd0)? as usize;
    let mut exif_ptr_pos = None;
    for i in 0..n {
        let e = ifd0 + 2 + 12 * i;
        if r16(e)? == 0x8769 {
            exif_ptr_pos = Some(e + 8);
        }
    }
    let mut out = tiff.to_vec();
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let mut entries: Vec<Vec<u8>> = Vec::new();
    if let Some(p) = exif_ptr_pos {
        let eo = r32(p)? as usize;
        let m = r16(eo)? as usize;
        for i in 0..m {
            let e = eo + 2 + 12 * i;
            if r16(e)? != 0x927C {
                entries.push(tiff[e..e + 12].to_vec());
            }
        }
    }
    let make = tiff_make(tiff).filter(|m| m != "Apple" && !m.is_empty());
    let mut tags: Vec<(u16, Vec<u8>)> = vec![(0x11, [ident.as_bytes(), b"\0"].concat())];
    if let Some(m) = &make {
        tags.push((ORIG_MAKE_TAG, [m.as_bytes(), b"\0"].concat()));
    }
    let mut mn = b"Apple iOS\0\0\x01MM".to_vec();
    mn.extend_from_slice(&(tags.len() as u16).to_be_bytes());
    let mut data_at = 14 + 2 + 12 * tags.len() + 4;
    let mut data = Vec::new();
    for (tag, v) in &tags {
        mn.extend_from_slice(&tag.to_be_bytes());
        mn.extend_from_slice(&2u16.to_be_bytes());
        mn.extend_from_slice(&(v.len() as u32).to_be_bytes());
        if v.len() <= 4 {
            let mut inline = [0u8; 4];
            inline[..v.len()].copy_from_slice(v);
            mn.extend_from_slice(&inline);
        } else {
            mn.extend_from_slice(&(data_at as u32).to_be_bytes());
            data.extend_from_slice(v);
            data_at += v.len();
        }
    }
    mn.extend_from_slice(&0u32.to_be_bytes());
    mn.extend_from_slice(&data);
    let mn_off = out.len();
    out.extend_from_slice(&mn);
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let mut ent = Vec::new();
    ent.extend_from_slice(&w16(0x927C));
    ent.extend_from_slice(&w16(7));
    ent.extend_from_slice(&w32(mn.len() as u32));
    ent.extend_from_slice(&w32(mn_off as u32));
    entries.push(ent);
    let tag_of = |x: &Vec<u8>| if big { u16::from_be_bytes([x[0], x[1]]) } else { u16::from_le_bytes([x[0], x[1]]) };
    entries.sort_by_key(tag_of);
    let new_ifd = out.len();
    out.extend_from_slice(&w16(entries.len() as u16));
    for e in &entries {
        out.extend_from_slice(e);
    }
    out.extend_from_slice(&w32(0));
    let Some(p) = exif_ptr_pos else { return ce("Exif 에 ExifIFD 가 없어요") };
    out[p..p + 4].copy_from_slice(&w32(new_ifd as u32));
    // Synology Photos 는 제조사가 Apple 인 사진만 같은 이름의 MOV 와 라이브 포토로 묶었다.
    if make.is_some() {
        if let Some((entry, n, _)) = make_entry(&out) {
            if n >= 6 {
                tiff_swap_make(&mut out, make.as_deref().unwrap_or(""), "Apple");
            } else {
                // 원래 자리가 좁으면 끝에 새로 쓰고 가리킨다
                if out.len() % 2 == 1 {
                    out.push(0);
                }
                let at = out.len() as u32;
                out.extend_from_slice(b"Apple\0");
                out[entry + 4..entry + 8].copy_from_slice(&w32(6));
                out[entry + 8..entry + 12].copy_from_slice(&w32(at));
            }
        }
    }
    Ok(out)
}

/// 영상을 떼어 낸 사진에서 모션 포토 표식을 같은 길이의 공백으로 지운다 (항목 위치가 안 바뀐다).
/// 표식이 남으면 다른 앱이 없는 영상을 재생하려 한다.
fn strip_motion_xmp(b: &mut [u8]) {
    let attr = regex::bytes::Regex::new(r#"(?:GCamera|Camera):(?:MotionPhoto|MicroVideo)\w*="[^"]*""#).expect("regex");
    let elem = regex::bytes::Regex::new(r"(?s-u)<(?:GCamera|Camera):(?:MotionPhoto|MicroVideo)\w*>[^<]*</(?:GCamera|Camera):\w+>").expect("regex");
    let li = regex::bytes::Regex::new(r"(?s-u)<rdf:li\b.*?</rdf:li>").expect("regex");
    let mut cut: Vec<_> = attr.find_iter(b).map(|m| m.range()).collect();
    cut.extend(elem.find_iter(b).map(|m| m.range()));
    cut.extend(li.find_iter(b).filter(|m| find_bytes(m.as_bytes(), b"video/mp4").is_some()).map(|m| m.range()));
    for r in cut {
        b[r].fill(b' ');
    }
}

/// Apple MakerNote 안에 원래 제조사를 적어 두는 칸 (Apple 이 쓰지 않는 번호). 되돌릴 때와 화면 표시에 쓴다.
const ORIG_MAKE_TAG: u16 = 0xF001;

fn tiff_num(t: &[u8], o: usize, n: usize) -> Option<usize> {
    let s = t.get(o..o.checked_add(n)?)?;
    let f = |a: usize, x: &u8| (a << 8) | *x as usize;
    Some(if t.starts_with(b"MM") { s.iter().fold(0, f) } else { s.iter().rev().fold(0, f) })
}

/// IFD 안에서 태그의 칸 위치
fn ifd_entry(t: &[u8], ifd: usize, tag: usize) -> Option<usize> {
    (0..tiff_num(t, ifd, 2)?).map(|i| ifd + 2 + 12 * i).find(|e| tiff_num(t, *e, 2) == Some(tag))
}

/// IFD0 의 Make: (칸 위치, 글자 수, 값 위치)
fn make_entry(t: &[u8]) -> Option<(usize, usize, usize)> {
    let e = ifd_entry(t, tiff_num(t, 4, 4)?, 0x010F)?;
    let n = tiff_num(t, e + 4, 4)?;
    let off = if n <= 4 { e + 8 } else { tiff_num(t, e + 8, 4)? };
    Some((e, n, off))
}

fn tiff_make(t: &[u8]) -> Option<String> {
    let (_, n, off) = make_entry(t)?;
    let v = t.get(off..off.checked_add(n)?)?;
    Some(String::from_utf8_lossy(v.split(|c| *c == 0).next()?).trim().to_string())
}

/// IFD0 의 Make 가 `from` 이면 같은 자리에 `to` 를 쓴다. 자리가 모자라면 그대로 둔다.
fn tiff_swap_make(tiff: &mut [u8], from: &str, to: &str) {
    if tiff_make(tiff).as_deref() != Some(from) {
        return;
    }
    let Some((_, n, off)) = make_entry(tiff) else { return };
    if n <= 4 || n <= to.len() {
        return;
    }
    let Some(v) = tiff.get_mut(off..off + n) else { return };
    v.fill(0);
    v[..to.len()].copy_from_slice(to.as_bytes());
}

/// Apple MakerNote 에 적어 둔 원래 제조사
pub(crate) fn original_make(mn: &[u8]) -> Option<String> {
    if !mn.starts_with(b"Apple iOS\0") {
        return None;
    }
    let n = u16::from_be_bytes(mn.get(14..16)?.try_into().ok()?) as usize;
    for i in 0..n {
        let e = 16 + 12 * i;
        if u16::from_be_bytes(mn.get(e..e + 2)?.try_into().ok()?) != ORIG_MAKE_TAG {
            continue;
        }
        let len = be32(mn, e + 4).ok()? as usize;
        let off = if len <= 4 { e + 8 } else { be32(mn, e + 8).ok()? as usize };
        let v = mn.get(off..off.checked_add(len)?)?;
        return Some(String::from_utf8_lossy(v.split(|c| *c == 0).next()?).into_owned()).filter(|m| !m.is_empty());
    }
    None
}

/// 라이브 포토로 바꾸며 Apple 로 적었던 제조사를 되돌린다. 아이폰 사진은 그대로다.
fn restore_make(tiff: &mut [u8], model: &str) {
    let noted = (|| {
        let ex = ifd_entry(tiff, tiff_num(tiff, 4, 4)?, 0x8769)?;
        let e = ifd_entry(tiff, tiff_num(tiff, ex + 8, 4)?, 0x927C)?;
        let (n, off) = (tiff_num(tiff, e + 4, 4)?, tiff_num(tiff, e + 8, 4)?);
        original_make(tiff.get(off..off.checked_add(n)?)?)
    })();
    // 0.82.11·0.83.0 에서 바꾼 갤럭시 사진에는 적어 둔 값이 없다
    if let Some(m) = noted.or_else(|| is_galaxy_model(model).then(|| "samsung".to_string())) {
        tiff_swap_make(tiff, "Apple", &m);
    }
}

/// 갤럭시에서 찍은 사진인지 (라이브 포토로 바꾸면 Make 만 Apple 이 된다)
pub(crate) fn is_galaxy_model(model: &str) -> bool {
    model.starts_with("Galaxy") || model.starts_with("SM-")
}

/// 갤럭시 모션 포토 HEIC -> (아이폰용 HEIC, MOV, 식별자)
pub fn galaxy_to_live(heic: &[u8]) -> R<(Vec<u8>, Vec<u8>, String)> {
    let Some((photo, mp4)) = read_galaxy(heic)? else { return ce("모션 포토가 아니에요") };
    let ident = uuid::Uuid::new_v4().to_string().to_uppercase();
    let tops = parse_boxes(&photo, 0, None)?;
    let mt = tops.iter().find(|t| t.typ == "meta").ok_or_else(|| ConvertError("meta 없음".into()))?.clone();
    let m = Meta::new(&photo, &mt)?;
    let exif = m.infe()?.into_iter().find(|x| x.typ == "Exif").ok_or_else(|| ConvertError("Exif 항목 없음".into()))?;
    let loc = m.iloc()?;
    let it = loc.items.iter().find(|x| x.id == exif.id).ok_or_else(|| ConvertError("Exif 위치 없음".into()))?.clone();
    if it.cm != 0 || it.ext.len() != 1 {
        return ce("Exif 위치 형식 미지원");
    }
    let raw = item_bytes(&photo, &it);
    let toff = be32(&raw, 0)? as usize;
    let tiff = raw.get(4 + toff..).ok_or_else(|| ConvertError("Exif 짧음".into()))?;
    let new_tiff = tiff_set_apple_makernote(tiff, &ident)?;
    let new_raw = cat(&[&(toff as u32).to_be_bytes(), &raw[4..4 + toff], &new_tiff]);
    let mut out = photo.clone();
    strip_motion_xmp(&mut out);
    out.extend_from_slice(&u32b(new_raw.len() as u32 + 8));
    out.extend_from_slice(b"mdat");
    let new_off = out.len();
    out.extend_from_slice(&new_raw);
    let (eo_pos, _, _) = it.ext[0];
    wr(&mut out, eo_pos, loc.osz, new_off as u64 - it.base)?;
    wr(&mut out, eo_pos + loc.osz, loc.lsz, new_raw.len() as u64)?;
    let info = exif_info(&photo);
    let ts = re_bytes_ts(&photo);
    let mov = mp4_to_mov(&mp4, &ident, &info, ts)?;
    Ok((out, mov, ident))
}

fn re_bytes_ts(b: &[u8]) -> Option<i64> {
    let r = regex::bytes::Regex::new(r#"MotionPhotoPresentationTimestampUs="(\d+)""#).ok()?;
    let c = r.captures(b)?;
    std::str::from_utf8(&c[1]).ok()?.parse().ok()
}

fn sef_record(typ: u16, name: &str, payload: &[u8]) -> Vec<u8> {
    let nb = name.as_bytes();
    let mut v = Vec::new();
    v.extend_from_slice(&0u16.to_le_bytes());
    v.extend_from_slice(&typ.to_le_bytes());
    v.extend_from_slice(&(nb.len() as u32).to_le_bytes());
    v.extend_from_slice(nb);
    v.extend_from_slice(payload);
    v
}

pub fn sefd_box(video_off: u32, video_len: u32, autoplay: Option<&[u8]>) -> Vec<u8> {
    let mut recs: Vec<(u16, &str, Vec<u8>)> = vec![(0x0a32, "MotionPhoto_Info", br#"{"auto-mode":{"types":"[motion]"}}"#.to_vec())];
    if let Some(a) = autoplay.filter(|a| !a.is_empty()) {
        recs.push((0x0a33, "MotionPhoto_AutoPlay", a.to_vec()));
    }
    recs.push((0x0a31, "MotionPhoto_Version", b"mpv3".to_vec()));
    recs.push((0x0a30, "MotionPhoto_Data", cat(&[b"mpv2", &video_off.to_be_bytes(), &video_len.to_be_bytes()])));
    let blobs: Vec<Vec<u8>> = recs.iter().map(|(t, n, d)| sef_record(*t, n, d)).collect();
    let total: usize = blobs.iter().map(|x| x.len()).sum();
    let mut ents = Vec::new();
    let mut run = 0;
    for bl in &blobs {
        ents.push(((total - run) as u32, bl.len() as u32));
        run += bl.len();
    }
    let d: Vec<u8> = blobs.concat();
    let mut sefh = b"SEFH".to_vec();
    sefh.extend_from_slice(&107u32.to_le_bytes());
    sefh.extend_from_slice(&(recs.len() as u32).to_le_bytes());
    for ((t, _, _), (off, ln)) in recs.iter().zip(ents.iter()) {
        sefh.extend_from_slice(&0u16.to_le_bytes());
        sefh.extend_from_slice(&t.to_le_bytes());
        sefh.extend_from_slice(&off.to_le_bytes());
        sefh.extend_from_slice(&ln.to_le_bytes());
    }
    let tail = cat(&[&(sefh.len() as u32).to_le_bytes(), b"SEFT"]);
    mkbox("sefd", &cat(&[&d, &sefh, &tail]))
}

// ---------------------------------------------------------------- JPEG 모션 포토

pub(crate) fn is_jpeg(b: &[u8]) -> bool {
    b.starts_with(&[0xFF, 0xD8])
}

/// 그림 데이터(SOS) 앞의 구간 가운데 `marker` 이고 `head` 로 시작하는 것 (마커부터 끝까지)
pub(crate) fn jpeg_segment(b: &[u8], marker: u8, head: &[u8]) -> Option<std::ops::Range<usize>> {
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xDA || m == 0xD9 {
            break;
        }
        let end = i + 2 + u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if end < i + 4 || end > b.len() {
            break;
        }
        if m == marker && b[i + 4..end].starts_with(head) {
            return Some(i..end);
        }
        i = end;
    }
    None
}

fn jpeg_app1(payload: &[u8]) -> R<Vec<u8>> {
    let len = u16::try_from(payload.len() + 2).map_err(|_| ConvertError("JPEG 구간이 너무 커요".into()))?;
    Ok(cat(&[&[0xFF, 0xE1], &len.to_be_bytes(), payload]))
}

/// `at` 자리의 `old` 바이트를 `new` 로 바꾼다. 뒤에 붙은 그림(HDR 게인맵 등)의 위치를 적은 MPF 표도 함께 고친다.
fn jpeg_splice(b: &[u8], at: std::ops::Range<usize>, new: &[u8]) -> Vec<u8> {
    let delta = new.len() as i64 - at.len() as i64;
    let mut out = cat(&[&b[..at.start], new, &b[at.end..]]);
    let Some(mpf) = jpeg_segment(b, 0xE2, b"MPF\0") else { return out };
    let before = mpf.start < at.start;
    let base = if before { mpf.start } else { (mpf.start as i64 + delta) as usize } + 8;
    let fix = (|| {
        let t = out.get(base..)?;
        let big = t.starts_with(b"MM");
        let e = ifd_entry(t, tiff_num(t, 4, 4)?, 0xB002)?;
        let (bytes, off) = (tiff_num(t, e + 4, 4)?, tiff_num(t, e + 8, 4)?);
        let mut edits = Vec::new();
        for i in 0..bytes / 16 {
            let row = off + 16 * i;
            // 첫 그림은 크기가, MPF 보다 앞에서 길이가 바뀌지 않았다면 나머지 그림은 위치가 달라진다
            let field = if i == 0 { row + 4 } else { row + 8 };
            if i == 0 || before {
                let v = (tiff_num(t, field, 4)? as i64 + delta) as u32;
                edits.push((base + field, if big { v.to_be_bytes() } else { v.to_le_bytes() }));
            }
        }
        Some(edits)
    })();
    for (pos, v) in fix.unwrap_or_default() {
        if let Some(d) = out.get_mut(pos..pos + 4) {
            d.copy_from_slice(&v);
        }
    }
    out
}

/// JPEG 모션 포토의 사진 부분과 영상 -> (아이폰용 JPEG, MOV, 식별자)
fn jpeg_to_live(photo: &[u8], mp4: &[u8], still_us: Option<i64>) -> R<(Vec<u8>, Vec<u8>, String)> {
    // 사진 끝(EOI) 뒤에 남는 삼성 꼬리표 조각은 버린다
    let end = rfind_bytes(photo, &[0xFF, 0xD9]).ok_or_else(|| ConvertError("JPEG 끝이 없어요".into()))? + 2;
    let mut still = photo[..end].to_vec();
    strip_motion_xmp(&mut still);
    let seg = jpeg_segment(&still, 0xE1, b"Exif\0\0").ok_or_else(|| ConvertError("Exif 없음".into()))?;
    let ident = uuid::Uuid::new_v4().to_string().to_uppercase();
    let info = exif_info(&still);
    let tiff = tiff_set_apple_makernote(&still[seg.start + 10..seg.end], &ident)?;
    let app1 = jpeg_app1(&cat(&[b"Exif\0\0", &tiff]))?;
    let out = jpeg_splice(&still, seg, &app1);
    let mov = mp4_to_mov(mp4, &ident, &info, still_us)?;
    Ok((out, mov, ident))
}

/// 아이폰식 JPEG(+MOV 에서 바꾼 MP4) -> 구글 규격 모션 포토 JPEG (XMP 표식 + 끝에 MP4)
fn live_to_motion_jpeg(jpeg: &[u8], mp4: &[u8], still_us: i64) -> R<Vec<u8>> {
    let mut still = jpeg.to_vec();
    let model = exif_info(&still).model;
    if let Some(seg) = jpeg_segment(&still, 0xE1, b"Exif\0\0") {
        restore_make(&mut still[seg.start + 10..seg.end], &model);
    }
    Ok(cat(&[&jpeg_motion_xmp(&still, mp4.len(), still_us)?, mp4]))
}

/// 사진의 XMP 에 모션 포토 표식을 넣는다. XMP 가 없으면 새로 만든다. 이미 목록(HDR 게인맵)이 있으면 영상 항목만 더한다.
fn jpeg_motion_xmp(still: &[u8], video_len: usize, ts_us: i64) -> R<Vec<u8>> {
    const HEAD: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
    let full = String::from_utf8(xmp(video_len, ts_us)).map_err(|e| ConvertError(e.to_string()))?.replace("image/heic", "image/jpeg");
    let Some(seg) = jpeg_segment(still, 0xE1, HEAD) else {
        let at = jpeg_segment(still, 0xE1, b"Exif\0\0").map_or(2, |r| r.end);
        return Ok(jpeg_splice(still, at..at, &jpeg_app1(&cat(&[HEAD, full.as_bytes()]))?));
    };
    let mut text = String::from_utf8(still[seg.start + 4 + HEAD.len()..seg.end].to_vec()).map_err(|_| ConvertError("XMP 가 글자가 아니에요".into()))?;
    // 새 설명 덩어리: 위에서 만든 XMP 의 rdf:Description 그대로
    let from = full.find("<rdf:Description").ok_or_else(|| ConvertError("XMP".into()))?;
    let to = full.find("</rdf:RDF>").ok_or_else(|| ConvertError("XMP".into()))?;
    let mut block = full[from..to].to_string();
    let listed = text.find("Container:Directory").and_then(|d| text[d..].find("</rdf:Seq>").map(|i| d + i));
    if let Some(at) = listed {
        let li = format!(
            r#"<rdf:li rdf:parseType="Resource"><Container:Item xmlns:Container="http://ns.google.com/photos/1.0/container/" xmlns:Item="http://ns.google.com/photos/1.0/container/item/" Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{video_len}" Item:Padding="0"/></rdf:li>"#
        );
        text.insert_str(at, &li);
        let dir = block.find("<Container:Directory>").ok_or_else(|| ConvertError("XMP".into()))?;
        let dir_end = block.find("</Container:Directory>").ok_or_else(|| ConvertError("XMP".into()))? + "</Container:Directory>".len();
        block.replace_range(dir..dir_end, "");
    }
    let at = text.rfind("</rdf:RDF>").ok_or_else(|| ConvertError("XMP 모양이 달라요".into()))?;
    text.insert_str(at, &block);
    Ok(jpeg_splice(still, seg, &jpeg_app1(&cat(&[HEAD, text.as_bytes()]))?))
}

/// 모션 포토(HEIC 의 mpvd, 또는 JPEG) -> (아이폰용 사진, MOV, 식별자). 모션 포토가 아니면 None.
pub fn motion_to_live(photo: &[u8]) -> R<Option<(Vec<u8>, Vec<u8>, String)>> {
    if !is_jpeg(photo) {
        return match read_galaxy(photo)? {
            Some(_) => galaxy_to_live(photo).map(Some),
            None => Ok(None),
        };
    }
    // 영상 위치는 색인기와 같은 방법(XMP, 삼성 꼬리표)으로 찾는다
    let d = tmpdir()?;
    let p = d.path().join("m.jpg");
    std::fs::write(&p, photo).map_err(|e| ConvertError(e.to_string()))?;
    let m = crate::worker::motion::analyze(&p, "image", photo.len() as i64);
    let (Some("embedded_range"), Some(off), Some(len)) = (m.source, m.offset, m.length) else { return Ok(None) };
    let (off, len) = (off as usize, len as usize);
    let video = photo.get(off..off + len).ok_or_else(|| ConvertError("영상 범위".into()))?;
    jpeg_to_live(&photo[..off], video, m.still_us).map(Some)
}

// ---------------------------------------------------------------- 아이폰 -> 갤럭시

pub fn apple_content_id(heic: &[u8]) -> Option<String> {
    let r = regex::bytes::Regex::new(r"[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}").ok()?;
    let end = heic.len().min(400000);
    r.find(&heic[..end]).map(|m| String::from_utf8_lossy(m.as_bytes()).into_owned())
}

fn xmp(video_len: usize, ts_us: i64) -> Vec<u8> {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core Test.SNAPSHOT">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
        xmlns:Container="http://ns.google.com/photos/1.0/container/"
        xmlns:Item="http://ns.google.com/photos/1.0/container/item/"
        xmlns:GCamera="http://ns.google.com/photos/1.0/camera/"
      GCamera:MotionPhoto="1"
      GCamera:MotionPhotoVersion="1"
      GCamera:MotionPhotoPresentationTimestampUs="{ts_us}">
      <Container:Directory>
        <rdf:Seq>
          <rdf:li rdf:parseType="Resource">
            <Container:Item
              Item:Semantic="Primary"
              Item:Mime="image/heic"
              Item:Padding="0"/>
          </rdf:li>
          <rdf:li rdf:parseType="Resource">
            <Container:Item
              Item:Mime="video/mp4"
              Item:Semantic="MotionPhoto"
              Item:Length="{video_len}"
              Item:Padding="0"/>
          </rdf:li>
        </rdf:Seq>
      </Container:Directory>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#
    )
    .into_bytes()
}

fn autoplay_clip(mp4: &[u8]) -> R<Vec<u8>> {
    let d = tmpdir()?;
    let a = d.path().join("a.mp4");
    let o = d.path().join("o.mp4");
    std::fs::write(&a, mp4).map_err(|e| ConvertError(e.to_string()))?;
    let mut args: Vec<String> = [
        "-i",
        a.to_str().unwrap(),
        "-t",
        "0.5",
        "-map",
        "0:v:0",
        "-c",
        "copy",
        "-brand",
        "mp42",
        "-f",
        "mp4",
        o.to_str().unwrap(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    hevc_tag(&mut args, mp4);
    ffmpeg(&args, 120)?;
    samsungize_mp4(&std::fs::read(&o).map_err(|e| ConvertError(e.to_string()))?, "SM-S948N")
}

/// 아이폰 라이브 포토(HEIC + MOV) -> 갤럭시식 모션 포토 HEIC
pub fn live_to_galaxy(heic: &[u8], mov: &[u8], still_us: Option<i64>, mp4_in: Option<Vec<u8>>, ap_in: Option<Vec<u8>>) -> R<Vec<u8>> {
    let mp4_raw = match mp4_in {
        Some(m) => m,
        None => mov_to_mp4(mov, &exif_info(heic))?,
    };
    let still = match still_us {
        Some(s) => s,
        None => {
            // 아이폰이 적어 둔 키 사진 시각을 쓰고, 못 읽으면(또는 영상 밖이면) 영상 길이의 절반
            let full = duration_us(&mp4_raw)?;
            match still_image_time_us(mov) {
                Some(t) if t >= 0 && t < full => t,
                _ => {
                    let d = full / 2;
                    if d == 0 {
                        1_500_000
                    } else {
                        d
                    }
                }
            }
        }
    };
    if is_jpeg(heic) {
        return live_to_motion_jpeg(heic, &mp4_raw, still);
    }
    let mp4 = samsungize_mp4(&mp4_raw, "SM-S948N")?;
    let ap = match ap_in {
        Some(a) => a,
        None => autoplay_clip(&mp4)?,
    };
    // 라이브 포토로 바꾸며 Apple 로 적었던 사진은 제조사를 되돌린다.
    let mut heic = heic.to_vec();
    let model = exif_info(&heic).model;
    if let Some(r) = exif_tiff_range(&heic) {
        restore_make(&mut heic[r], &model);
    }
    let heic = &heic[..];
    let tops = parse_boxes(heic, 0, None)?;
    let mt = tops.iter().find(|t| t.typ == "meta").ok_or_else(|| ConvertError("meta 없음".into()))?.clone();
    let (mo, ms, mh) = (mt.off, mt.size, mt.hdr);
    let m = Meta::new(heic, &mt)?;
    let loc = m.iloc()?;
    let items = m.infe()?;
    let new_id = items.iter().map(|x| x.id).max().unwrap_or(0) + 1;
    let iinf = m.get("iinf")?.clone();
    let iver = heic[iinf.off + iinf.hdr];
    if iver != 0 && new_id >= 1 << 16 {
        return ce("항목 번호 초과");
    }
    let sef_size = sefd_box(0, 0, Some(&ap)).len();
    let xmpb = xmp(mp4.len() + sef_size, still);
    let infe = mkbox(
        "infe",
        &cat(&[&[2u8, 0, 0, 0], &(new_id as u16).to_be_bytes(), &0u16.to_be_bytes(), b"mime", b"\0", b"application/rdf+xml\0"]),
    );
    let (io, isz_, ih) = (iinf.off, iinf.size, iinf.hdr);
    let cnt_sz = if iver == 0 { 2 } else { 4 };
    let cnt_pos = io + ih + 4;
    let cnt = heic[cnt_pos..cnt_pos + cnt_sz].iter().fold(0u64, |a, x| (a << 8) | *x as u64);
    let mut new_iinf = heic[io..io + isz_].to_vec();
    new_iinf.extend_from_slice(&infe);
    wr(&mut new_iinf, ih + 4, cnt_sz, cnt + 1)?;
    let l = new_iinf.len() as u32;
    new_iinf[0..4].copy_from_slice(&l.to_be_bytes());
    let ilocb = m.get("iloc")?.clone();
    let (lo, ls, lh) = (ilocb.off, ilocb.size, ilocb.hdr);
    let ver = loc.ver;
    let mut row = Vec::new();
    if ver < 2 {
        row.extend_from_slice(&(new_id as u16).to_be_bytes());
    } else {
        row.extend_from_slice(&new_id.to_be_bytes());
    }
    if ver == 1 || ver == 2 {
        row.extend_from_slice(&0u16.to_be_bytes());
    }
    row.extend_from_slice(&0u16.to_be_bytes());
    row.extend(std::iter::repeat_n(0u8, loc.bsz));
    row.extend_from_slice(&1u16.to_be_bytes());
    if (ver == 1 || ver == 2) && loc.isz > 0 {
        row.extend(std::iter::repeat_n(0u8, loc.isz));
    }
    let ext_pos_in_row = row.len();
    row.extend(std::iter::repeat_n(0u8, loc.osz + loc.lsz));
    let mut new_iloc = heic[lo..lo + ls].to_vec();
    new_iloc.extend_from_slice(&row);
    let cp = lh + 4 + 2;
    if ver < 2 {
        let n = be16(&new_iloc, cp)?;
        new_iloc[cp..cp + 2].copy_from_slice(&(n + 1).to_be_bytes());
    } else {
        let n = be32(&new_iloc, cp)?;
        new_iloc[cp..cp + 4].copy_from_slice(&(n + 1).to_be_bytes());
    }
    let l = new_iloc.len() as u32;
    new_iloc[0..4].copy_from_slice(&l.to_be_bytes());
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for c in &m.children {
        if c.typ == "iinf" {
            parts.push(new_iinf.clone());
        } else if c.typ == "iloc" {
            parts.push(new_iloc.clone());
        } else {
            parts.push(heic[c.off..c.off + c.size].to_vec());
        }
    }
    let mut meta_payload = heic[mo + mh..mo + mh + 4].to_vec();
    for p in &parts {
        meta_payload.extend_from_slice(p);
    }
    let new_meta = mkbox("meta", &meta_payload);
    let delta = new_meta.len() as i64 - ms as i64;
    let mut out = cat(&[&heic[..mo], &new_meta, &heic[mo + ms..]]);
    let mut pos = mo + mh + 4;
    let mut iloc_start = 0usize;
    for (p, c) in parts.iter().zip(m.children.iter()) {
        if c.typ == "iloc" {
            iloc_start = pos;
        }
        pos += p.len();
    }
    let end_meta = (mo + ms) as u64;
    for it in &loc.items {
        if it.cm != 0 {
            continue;
        }
        if loc.bsz > 0 {
            if let Some(first) = it.ext.first() {
                if it.base + first.1 >= end_meta {
                    wr(&mut out, iloc_start + (it.base_pos - lo), loc.bsz, (it.base as i64 + delta) as u64)?;
                }
            }
        } else {
            for (eo_pos, eo, _) in &it.ext {
                if *eo >= end_meta {
                    wr(&mut out, iloc_start + (eo_pos - lo), loc.osz, (*eo as i64 + delta) as u64)?;
                }
            }
        }
    }
    out.extend_from_slice(&u32b(xmpb.len() as u32 + 8));
    out.extend_from_slice(b"mdat");
    let xmp_off = out.len();
    out.extend_from_slice(&xmpb);
    out.extend_from_slice(&u32b(mp4.len() as u32 + 8));
    out.extend_from_slice(b"mpvd");
    let video_off = out.len();
    out.extend_from_slice(&mp4);
    out.extend_from_slice(&sefd_box(video_off as u32, mp4.len() as u32, Some(&ap)));
    let row_start = iloc_start + new_iloc.len() - row.len();
    wr(&mut out, row_start + ext_pos_in_row, loc.osz, xmp_off as u64)?;
    wr(&mut out, row_start + ext_pos_in_row + loc.osz, loc.lsz, xmpb.len() as u64)?;
    fix_motion_offset(&out)
}

pub fn fix_motion_offset(heic: &[u8]) -> R<Vec<u8>> {
    let tops = parse_boxes(heic, 0, None)?;
    let mp = tops.iter().find(|t| t.typ == "mpvd").ok_or_else(|| ConvertError("mpvd 없음".into()))?;
    let mut out = heic.to_vec();
    let j = rfind_bytes(&out, b"MotionPhoto_Datampv2").ok_or_else(|| ConvertError("MotionPhoto_Data 없음".into()))?;
    out[j + 20..j + 24].copy_from_slice(&((mp.off + mp.hdr) as u32).to_be_bytes());
    out[j + 24..j + 28].copy_from_slice(&((mp.size - mp.hdr) as u32).to_be_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_still_has_no_motion_marks() {
        let x = br#"<d GCamera:MotionPhoto="1" GCamera:MotionPhotoVersion="1" k="v"><rdf:li a="1"><Item:Mime="image/heic"/></rdf:li><rdf:li a="2"><Item:Mime="video/mp4"/></rdf:li></d>"#;
        let mut b = x.to_vec();
        strip_motion_xmp(&mut b);
        let s = String::from_utf8(b).unwrap();
        assert_eq!(s.len(), x.len());
        assert!(!s.contains("MotionPhoto") && !s.contains("video/mp4"));
        assert!(s.contains("image/heic") && s.contains(r#"k="v""#));
    }

    #[test]
    fn make_swaps_both_ways_in_place() {
        // II TIFF: IFD0 에 Make(ASCII 8) 하나
        let mut t = b"II\x2a\0\x08\0\0\0\x01\0\x0f\x01\x02\0\x08\0\0\0\x1a\0\0\0\0\0\0\0samsung\0".to_vec();
        let orig = t.clone();
        tiff_swap_make(&mut t, "samsung", "Apple");
        assert_eq!(&t[26..], b"Apple\0\0\0");
        tiff_swap_make(&mut t, "samsung", "Apple"); // 이미 Apple 이면 그대로
        tiff_swap_make(&mut t, "Apple", "samsung");
        assert_eq!(t, orig);
    }

    /// II TIFF: IFD0 에 Make 와 ExifIFD(빈 칸 하나)
    fn tiff(make: &str) -> Vec<u8> {
        let n = make.len() + 1;
        let mut t = b"II\x2a\0\x08\0\0\0\x02\0".to_vec();
        let exif_at = 38u32;
        let make_at = exif_at + 2 + 12 + 4;
        t.extend_from_slice(&[0x0f, 0x01, 2, 0]);
        t.extend_from_slice(&(n as u32).to_le_bytes());
        if n <= 4 {
            let mut v = [0u8; 4];
            v[..make.len()].copy_from_slice(make.as_bytes());
            t.extend_from_slice(&v);
        } else {
            t.extend_from_slice(&make_at.to_le_bytes());
        }
        t.extend_from_slice(&[0x69, 0x87, 4, 0, 1, 0, 0, 0]);
        t.extend_from_slice(&exif_at.to_le_bytes());
        t.extend_from_slice(&[0; 4]);
        assert_eq!(t.len(), exif_at as usize);
        t.extend_from_slice(&[1, 0, 0x03, 0x90, 2, 0, 2, 0, 0, 0, b'x', 0, 0, 0, 0, 0, 0, 0]);
        t.extend_from_slice(make.as_bytes());
        t.push(0);
        t
    }

    #[test]
    fn any_make_becomes_apple_and_comes_back() {
        for make in ["samsung", "Google", "Xiaomi", "vivo", "LG"] {
            let mut t = tiff_set_apple_makernote(&tiff(make), "00000000-1111-4000-8000-0123456789AB").unwrap();
            assert_eq!(tiff_make(&t).as_deref(), Some("Apple"), "{make}");
            restore_make(&mut t, "Some Model");
            assert_eq!(tiff_make(&t).as_deref(), Some(make));
        }
        let mut iphone = tiff_set_apple_makernote(&tiff("Apple"), "00000000-1111-4000-8000-0123456789AB").unwrap();
        restore_make(&mut iphone, "iPhone 17 Pro");
        assert_eq!(tiff_make(&iphone).as_deref(), Some("Apple"));
    }

    #[test]
    fn motion_xmp_goes_into_jpeg() {
        let jpeg = [&[0xFF, 0xD8][..], &[0xFF, 0xDA, 0, 2, 1, 2], &[0xFF, 0xD9]].concat();
        let out = jpeg_motion_xmp(&jpeg, 1234, 5).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains(r#"GCamera:MotionPhoto="1""#) && text.contains(r#"Item:Length="1234""#) && text.contains("image/jpeg"));
        // HDR 목록이 이미 있으면 영상 항목만 더하고 목록은 하나
        let old = br#"http://ns.adobe.com/xap/1.0/\0<x><rdf:RDF><Container:Directory><rdf:Seq><rdf:li>g</rdf:li></rdf:Seq></Container:Directory></rdf:RDF></x>"#;
        let mut head = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        head.extend_from_slice(&old[old.windows(3).position(|w| w == b"<x>").unwrap()..]);
        let with = [&[0xFF, 0xD8][..], &jpeg_app1(&head).unwrap(), &jpeg[2..]].concat();
        let out = String::from_utf8_lossy(&jpeg_motion_xmp(&with, 77, 5).unwrap()).into_owned();
        assert_eq!(out.matches("<Container:Directory>").count(), 1);
        assert!(out.contains(r#"Item:Length="77""#) && out.contains("<rdf:li>g</rdf:li>"));
    }

    #[test]
    fn splice_keeps_mpf_sizes() {
        // MPF: IFD 에 MPEntry(0xB002) 하나, 그림 두 장
        let mut mpf = b"MPF\0MM\0\x2a\0\0\0\x08\0\x01\xb0\x02\0\x07\0\0\0\x20\0\0\0\x1a\0\0\0\0".to_vec();
        for (size, off) in [(500u32, 0u32), (60, 400)] {
            mpf.extend_from_slice(&[0; 4]);
            mpf.extend_from_slice(&size.to_be_bytes());
            mpf.extend_from_slice(&off.to_be_bytes());
            mpf.extend_from_slice(&[0; 4]);
        }
        let seg = [&[0xFF, 0xE2][..], &(mpf.len() as u16 + 2).to_be_bytes(), &mpf].concat();
        let b = [&[0xFF, 0xD8][..], &jpeg_app1(b"Exif\0\0aa").unwrap(), &seg, &[0xFF, 0xD9]].concat();
        let at = jpeg_segment(&b, 0xE1, b"Exif\0\0").unwrap();
        let rows = |o: &[u8]| {
            let m = jpeg_segment(o, 0xE2, b"MPF\0").unwrap().start + 8 + 0x1a;
            [m + 4, m + 20, m + 24].map(|p| be32(o, p).unwrap())
        };
        // MPF 앞에서 10바이트 늘면: 첫 그림 크기만 +10, 둘 사이 거리는 첫 그림이 늘어난 만큼
        let out = jpeg_splice(&b, at, &jpeg_app1(b"Exif\0\0aaaaaaaaaaaa").unwrap());
        assert_eq!(rows(&out), [510, 60, 400]);
        // MPF 뒤에서 늘면 MPF 기준의 둘째 그림 위치도 밀린다
        let end = b.len() - 2;
        let out = jpeg_splice(&b, end..end, &[0; 10]);
        assert_eq!(rows(&out), [510, 60, 410]);
    }

    #[test]
    fn still_image_time_round_trips() {
        let mut mv = vec![0u8; 100];
        mv[12..16].copy_from_slice(&600u32.to_be_bytes()); // timescale
        mv[16..20].copy_from_slice(&1506u32.to_be_bytes()); // duration (2.51초)
        let mov = cat(&[&mkbox("ftyp", b"qt  "), &mkbox("mdat", b"data"), &mkbox("moov", &mkbox("mvhd", &mv))]);
        assert_eq!(still_image_time_us(&mov), None, "트랙이 없으면 모른다");
        let with = add_still_image_time(&mov, 1_000_000).unwrap();
        assert_eq!(still_image_time_us(&with), Some(1_000_000));
        let with = add_still_image_time(&mov, 0).unwrap();
        assert_eq!(still_image_time_us(&with), Some(0));
    }

    #[test]
    fn mov_keys_move_to_moov() {
        let keys = cat(&[&mkbox("hdlr", b"h"), &mkbox("keys", b"k")]);
        let udta = mkbox("udta", &cat(&[&mkbox("meta", &cat(&[&[0u8; 4], &keys])), &mkbox("loci", b"l")]));
        let head = cat(&[&mkbox("ftyp", b"qt  "), &mkbox("mdat", b"data")]);
        let mov = cat(&[&head, &mkbox("moov", &cat(&[&mkbox("mvhd", b"v"), &udta]))]);
        let moved = cat(&[&mkbox("mvhd", b"v"), &mkbox("meta", &keys), &mkbox("udta", &mkbox("loci", b"l"))]);
        assert_eq!(meta_to_moov(&mov).unwrap(), cat(&[&head, &mkbox("moov", &moved)]));
    }
}
