//! 동영상의 촬영 기기 정보(제조사, 모델, 렌즈, 펌웨어)와 촬영 설정을 여러 곳에서 찾아 모은다 (예전 worker/vdevice.py).
//!
//!   1. ffprobe 태그  2. MP4/MOV 상자(udta, meta 의 XML, XMP, 데이터 트랙)  3. 같은 이름의 보조 파일(.SRT, M01.XML, .THM, .XMP)
//!   4. 파일 이름 규칙 (마지막 수단, "추정"으로 표시)
//! 원본은 읽기만 한다. 값을 지어내지 않고, 출처를 함께 남긴다.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Map, Value as J};

const MAX_READ: i64 = 8 * 1024 * 1024;
const MAX_BOXES: usize = 4000;
const SIDECAR_MAX: u64 = 2 * 1024 * 1024;
const XMP_UUID: [u8; 16] = [0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC];

fn ascii_runs(b: &[u8]) -> Vec<&[u8]> {
    static R: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| regex::bytes::Regex::new(r"(?-u)[\x20-\x7e]{4,}").unwrap());
    r.find_iter(b).map(|m| m.as_bytes()).collect()
}

/// 바이트를 UTF-8 로 읽되 잘못된 부분은 버린다 (파이썬 decode("utf-8", "ignore"))
pub fn decode_ignore(b: &[u8]) -> String {
    let mut out = String::new();
    let mut rest = b;
    loop {
        match std::str::from_utf8(rest) {
            Ok(s) => {
                out.push_str(s);
                break;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                out.push_str(std::str::from_utf8(good).unwrap_or(""));
                let skip = e.error_len().unwrap_or(bad.len()).max(1);
                rest = &bad[skip.min(bad.len())..];
                if rest.is_empty() {
                    break;
                }
            }
        }
    }
    out
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

fn is_ctrl(c: char) -> bool {
    matches!(c as u32, 0x00..=0x08 | 0x0b..=0x1f | 0x7f)
}

pub fn clean_str(s: &str) -> Option<String> {
    let s: String = s.chars().filter(|c| !is_ctrl(*c)).collect();
    let s: String = s.trim().chars().take(200).collect();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn clean_b(b: &[u8]) -> Option<String> {
    clean_str(&decode_ignore(b))
}

fn clean_opt(v: Option<&str>) -> Option<String> {
    v.and_then(clean_str)
}

pub fn norm_make(v: Option<&str>) -> Option<String> {
    let s = clean_opt(v)?;
    let m = match s.to_lowercase().as_str() {
        "sony" | "sony corporation" => "Sony",
        "canon" | "canon inc." => "Canon",
        "nikon" | "nikon corporation" => "Nikon",
        "panasonic" => "Panasonic",
        "fujifilm" | "fuji photo film co., ltd." => "Fujifilm",
        "olympus" | "olympus corporation" => "Olympus",
        "om digital solutions" | "om system" => "OM System",
        "samsung" | "samsung electronics" => "Samsung",
        "dji" => "DJI",
        "gopro" => "GoPro",
        "apple" => "Apple",
        "google" => "Google",
        "xiaomi" => "Xiaomi",
        "huawei" => "Huawei",
        "oneplus" => "OnePlus",
        "oppo" => "OPPO",
        "vivo" => "vivo",
        "lge" | "lg electronics" => "LG",
        "motorola" => "Motorola",
        "leica" | "leica camera ag" => "Leica",
        "ricoh" => "Ricoh",
        "pentax" => "Pentax",
        "sigma" => "Sigma",
        "blackmagic design" => "Blackmagic Design",
        "insta360" => "Insta360",
        "hasselblad" => "Hasselblad",
        "garmin" => "Garmin",
        _ => return Some(s),
    };
    Some(m.to_string())
}

fn dji_code_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "FC220" => "Mavic Pro",
        "FC6310" => "Phantom 4 Pro",
        "FC2204" => "Mavic 2 Zoom",
        "L1D-20C" => "Mavic 2 Pro",
        "L2D-20C" => "Mavic 3",
        "FC7203" => "Mavic Mini",
        "FC7303" => "Mini 2",
        "FC3170" => "Mavic Air 2",
        "FC3411" => "Air 2S",
        "FC3582" => "Mini 3 Pro",
        _ => return None,
    })
}

fn gopro_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "HD6" => "HERO6 Black",
        "HD7" => "HERO7",
        "HD8" => "HERO8 Black",
        "HD9" => "HERO9 Black",
        "HD10" => "HERO10 Black",
        "HD11" => "HERO11 Black",
        "HD12" => "HERO12 Black",
        "HD13" => "HERO13 Black",
        _ => return None,
    })
}

fn sony_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "ILCE-7CM2" => "\u{3b1}7C II",
        "ILCE-7CR" => "\u{3b1}7CR",
        "ILCE-7C" => "\u{3b1}7C",
        "ILCE-7M4" => "\u{3b1}7 IV",
        "ILCE-7M3" => "\u{3b1}7 III",
        "ILCE-7SM3" => "\u{3b1}7S III",
        "ILCE-7RM5" => "\u{3b1}7R V",
        "ILCE-7RM4" => "\u{3b1}7R IV",
        "ILCE-9M3" => "\u{3b1}9 III",
        "ILCE-1" => "\u{3b1}1",
        "ILCE-6700" => "\u{3b1}6700",
        "ILCE-6400" => "\u{3b1}6400",
        "ILCE-6600" => "\u{3b1}6600",
        "ZV-E1" => "ZV-E1",
        "ZV-E10" => "ZV-E10",
        "ZV-1" => "ZV-1",
        "ZV-1M2" => "ZV-1 II",
        "ILME-FX3" => "FX3",
        "ILME-FX30" => "FX30",
        "ILME-FX6" => "FX6",
        "ILCE-7RM3" => "\u{3b1}7R III",
        "ILCE-7M2" => "\u{3b1}7 II",
        "ILCE-7" => "\u{3b1}7",
        "ILCE-6000" => "\u{3b1}6000",
        "ILCE-6100" => "\u{3b1}6100",
        "ILCE-6300" => "\u{3b1}6300",
        "ILCE-6500" => "\u{3b1}6500",
        "DSC-RX100M7" => "RX100 VII",
        "DSC-RX100M6" => "RX100 VI",
        "DSC-RX100M5A" => "RX100 V A",
        "DSC-RX100M5" => "RX100 V",
        "DSC-RX100M4" => "RX100 IV",
        "DSC-RX100M3" => "RX100 III",
        "DSC-RX100M2" => "RX100 II",
        "DSC-RX100" => "RX100",
        "DSC-RX10M4" => "RX10 IV",
        _ => return None,
    })
}

const SONY_CODES: &[&str] = &[
    "ILCE-7CM2", "ILCE-7CR", "ILCE-7C", "ILCE-7M4", "ILCE-7M3", "ILCE-7SM3", "ILCE-7RM5", "ILCE-7RM4", "ILCE-9M3", "ILCE-1", "ILCE-6700", "ILCE-6400",
    "ILCE-6600", "ZV-1M2", "ILME-FX3", "ILME-FX30", "ILME-FX6", "ILCE-7RM3", "ILCE-7M2", "ILCE-7", "ILCE-6000", "ILCE-6100", "ILCE-6300", "ILCE-6500",
    "DSC-RX100M7", "DSC-RX100M6", "DSC-RX100M5A", "DSC-RX100M5", "DSC-RX100M4", "DSC-RX100M3", "DSC-RX100M2", "DSC-RX100", "DSC-RX10M4",
];
const DJI_CODES: &[&str] = &["FC220", "FC6310", "FC2204", "L1D-20C", "L2D-20C", "FC7203", "FC7303", "FC3170", "FC3411", "FC3582"];

/// 사진 EXIF 의 카메라 코드형 모델(대문자) → 판매 이름 (0.88.19, `devnames`). 휴대폰은 구글 목록이 맡는다.
pub fn camera_code_name(_make: &str, code: &str) -> Option<String> {
    if let Some(n) = sony_name(code) {
        return Some(n.to_string());
    }
    dji_code_name(code).map(|n| format!("DJI {n}"))
}

/// (코드, 판매 이름) 전부: 제품 이름 검색용
pub fn camera_codes() -> Vec<(&'static str, String)> {
    SONY_CODES.iter().chain(DJI_CODES).filter_map(|c| camera_code_name("", c).map(|n| (*c, n))).collect()
}

fn filename_make(base: &str) -> Option<&'static str> {
    let rules: [(&regex::Regex, &str); 8] = [
        (re!(r"(?i)^DJI[_-]"), "DJI"),
        (re!(r"(?i)^(GOPR\d{4}|G[HXLP]\d{6}|GP\d{6})\."), "GoPro"),
        (re!(r"(?i)^MVI_\d{4}\."), "Canon"),
        (re!(r"(?i)^DSC_\d{4}\."), "Nikon"),
        (re!(r"(?i)^PXL_\d{8}_"), "Google"),
        (re!(r"(?i)^P1\d{6}\."), "Panasonic"),
        (re!(r"(?i)^MAH\d{5}\."), "Sony"),
        (re!(r"(?i)^C\d{4}\.MP4$"), "Sony"),
    ];
    rules.iter().find(|(r, _)| r.is_match(base)).map(|(_, m)| *m)
}

// ---------------------------------------------------------------- MP4/MOV 상자
fn read_at(f: &mut File, pos: u64, n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    if f.seek(SeekFrom::Start(pos)).is_err() {
        return vec![];
    }
    let mut got = 0;
    while got < n {
        match f.read(&mut buf[got..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => got += k,
        }
    }
    buf.truncate(got);
    buf
}

/// (type, 내용 시작, 끝)
fn boxes(f: &mut File, start: u64, end: u64) -> Vec<([u8; 4], u64, u64)> {
    let mut out = Vec::new();
    let mut pos = start;
    while pos + 8 <= end && out.len() < MAX_BOXES {
        let h = read_at(f, pos, 8);
        if h.len() < 8 {
            break;
        }
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let typ = [h[4], h[5], h[6], h[7]];
        let mut hdr = 8;
        if size == 1 {
            let e = read_at(f, pos + 8, 8);
            if e.len() < 8 {
                break;
            }
            size = u64::from_be_bytes(e[..8].try_into().unwrap());
            hdr = 16;
        } else if size == 0 {
            size = end - pos;
        }
        if size < hdr {
            break;
        }
        out.push((typ, pos + hdr, (pos.saturating_add(size)).min(end)));
        pos = pos.saturating_add(size);
    }
    out
}

/// QuickTime 문자열 상자: [길이 2][언어 2][글자] 형식이거나 그냥 글자
fn qt_text(b: &[u8]) -> Option<String> {
    let mut b = b;
    if b.len() >= 4 && u16::from_be_bytes([b[0], b[1]]) as usize == b.len() - 4 {
        b = &b[4..];
    }
    let runs = ascii_runs(b);
    if !runs.is_empty() {
        let mut best = runs[0];
        for r in &runs {
            if r.len() > best.len() {
                best = r;
            }
        }
        return clean_b(best);
    }
    if b.is_ascii() {
        clean_b(b)
    } else {
        None
    }
}

#[derive(Default)]
struct Track {
    index: usize,
    handler: Option<String>,
    name: Option<String>,
    entry: Option<String>,
}

#[derive(Default)]
struct Scan {
    udta: Vec<(String, Vec<u8>)>,
    xml: Vec<String>,
    xmp: Vec<String>,
    boxes: Vec<String>,
    tracks: Vec<Track>,
}

impl Scan {
    fn ud(&self, k: &str) -> Option<&Vec<u8>> {
        self.udta.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
}

struct Reader {
    f: File,
    budget: i64,
}

impl Reader {
    fn read(&mut self, a: u64, b: u64, cap: i64) -> Vec<u8> {
        let n = (b as i64 - a as i64).min(cap).min(self.budget).max(0) as usize;
        let d = read_at(&mut self.f, a, n);
        self.budget -= d.len() as i64;
        d
    }
}

fn scan_boxes(path: &Path) -> std::io::Result<Scan> {
    let f = File::open(path)?;
    let total = f.metadata()?.len();
    let mut r = Reader { f, budget: MAX_READ };
    let mut out = Scan::default();
    let mut ti = 0;
    for (typ, s, e) in boxes(&mut r.f, 0, total) {
        let name = latin1(&typ);
        if name == "moov" {
            for (t2, s2, e2) in boxes(&mut r.f, s, e) {
                let n2 = latin1(&t2);
                if n2 == "udta" {
                    udta(&mut r, &mut out, s2, e2, "moov/udta");
                } else if n2 == "meta" {
                    meta(&mut r, &mut out, s2, e2, "moov");
                } else if n2 == "trak" {
                    trak(&mut r, &mut out, s2, e2, ti);
                    ti += 1;
                } else if n2 == "uuid" {
                    let d = r.read(s2, e2, 4 << 20);
                    if d.len() >= 16 && d[..16] == XMP_UUID {
                        out.xmp.push(decode_ignore(&d[16..]));
                        out.boxes.push("moov/uuid(XMP)".into());
                    }
                }
            }
        } else if name == "uuid" {
            let d = r.read(s, e, 4 << 20);
            if d.len() >= 16 && d[..16] == XMP_UUID {
                out.xmp.push(decode_ignore(&d[16..]));
                out.boxes.push("uuid(XMP)".into());
            }
        } else if ["ftyp", "mdat", "free", "skip", "wide"].contains(&name.as_str()) {
            continue;
        } else {
            out.boxes.push(name);
        }
    }
    Ok(out)
}

fn meta(r: &mut Reader, out: &mut Scan, a: u64, b: u64, where_: &str) {
    for (typ, s, e) in boxes(&mut r.f, a + 4, b) {
        let name = latin1(&typ);
        out.boxes.push(format!("{where_}/meta/{name}"));
        if name.trim().to_lowercase() == "xml" {
            let d = r.read(s + 4, e, 1 << 20);
            if d.contains(&b'<') {
                out.xml.push(decode_ignore(&d));
            }
        }
    }
}

fn udta(r: &mut Reader, out: &mut Scan, a: u64, b: u64, where_: &str) {
    for (typ, s, e) in boxes(&mut r.f, a, b) {
        let name = latin1(&typ);
        out.boxes.push(format!("{where_}/{name}"));
        if name == "meta" {
            meta(r, out, s, e, where_);
        } else if e - s <= 200_000 && out.ud(&name).is_none() {
            let d = r.read(s, e, 200_000);
            out.udta.push((name, d));
        } else if name == "smta" && out.ud(&name).is_none() {
            // 갤럭시 smta 는 썸네일(sthm/stjp)이 들어 있으면 수백 KB 가 된다. 큰 하위 칸은 건너뛰고 작은 칸(mdln 등)만 읽는다.
            let d = smta_small(r, s, e);
            out.udta.push((name, d));
        }
    }
}

/// 큰 smta 에서 작은 하위 칸만 [크기]["이름"][내용] 그대로 이어 붙인다. smta 는 앞 4바이트(version/flags) 뒤에 칸이 온다.
fn smta_small(r: &mut Reader, s: u64, e: u64) -> Vec<u8> {
    let mut d = Vec::new();
    for (_, cs, ce) in boxes(&mut r.f, s + 4, e) {
        if ce - cs <= 4096 {
            d.extend(r.read(cs - 8, ce, 4104));
        }
    }
    if samsung_mdln(&d).is_none() {
        d.extend(r.read(e.saturating_sub(64 * 1024).max(s), e, 64 * 1024)); // 칸 구조가 다르면 끝쪽만
    }
    d
}

fn trak(r: &mut Reader, out: &mut Scan, a: u64, b: u64, idx: usize) {
    let mut info = Track { index: idx, ..Default::default() };
    for (typ, s, e) in boxes(&mut r.f, a, b) {
        if &typ != b"mdia" {
            continue;
        }
        for (t2, s2, e2) in boxes(&mut r.f, s, e) {
            if &t2 == b"hdlr" {
                let d = r.read(s2, e2, 256);
                if d.len() >= 24 {
                    info.handler = Some(latin1(&d[8..12]));
                    let nm = d[24..].split(|c| *c == 0).next().unwrap_or(&[]);
                    let nm = if !nm.is_empty() && nm[0] as usize == nm.len() - 1 { &nm[1..] } else { nm };
                    info.name = clean_b(nm);
                }
            } else if &t2 == b"minf" {
                for (t3, s3, e3) in boxes(&mut r.f, s2, e2) {
                    if &t3 != b"stbl" {
                        continue;
                    }
                    for (t4, s4, e4) in boxes(&mut r.f, s3, e3) {
                        if &t4 == b"stsd" {
                            let d = r.read(s4, e4, 64);
                            if d.len() >= 16 {
                                info.entry = Some(latin1(&d[12..16]));
                            }
                        }
                    }
                }
            }
        }
    }
    out.tracks.push(info);
}

/// 상자 경로를 가리지 않고 moov 안의 <Device .../> 요소를 찾는다
fn moov_xml(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let total = f.metadata().ok()?.len();
    for (typ, s, e) in boxes(&mut f, 0, total) {
        if &typ == b"moov" {
            let data = read_at(&mut f, s, (e - s).min(6 * 1024 * 1024) as usize);
            static R: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
            let r = R.get_or_init(|| regex::bytes::Regex::new(r"(?-u)<Device\b[^>]*>").unwrap());
            let m = r.find(&data)?;
            let a = m.start().saturating_sub(200);
            let b = (m.end() + 2000).min(data.len());
            return Some(decode_ignore(&data[a..b]));
        }
    }
    None
}

// ---------------------------------------------------------------- 벤더별 해석
struct Fields {
    make: Option<String>,
    model: Option<String>,
    lens: Option<String>,
    software: Option<String>,
}

fn xmp_fields(xml: &str) -> Fields {
    let g = |tag: &str| -> Option<String> {
        let t = regex::escape(tag);
        let a = regex::Regex::new(&format!(r"<{t}>\s*([^<]+?)\s*</{t}>")).ok()?;
        let b = regex::Regex::new(&format!(r#"{t}="([^"]+)""#)).ok()?;
        let c = a.captures(xml).or_else(|| b.captures(xml))?;
        clean_str(&c[1])
    };
    Fields { make: g("tiff:Make"), model: g("tiff:Model"), lens: g("aux:Lens").or_else(|| g("exifEX:LensModel")), software: g("xmp:CreatorTool") }
}

fn sony_xml(xml: &str) -> Option<Fields> {
    let d = re!(r"<Device\b[^>]*>").find(xml)?;
    let mut make = None;
    let mut model = None;
    for c in re!(r#"(\w+)="([^"]*)""#).captures_iter(d.as_str()) {
        match &c[1] {
            "manufacturer" => make = Some(c[2].to_string()),
            "modelName" => model = Some(c[2].to_string()),
            _ => {}
        }
    }
    let lens = re!(r#"<(?:Lens|LensUnitMetadata)\b[^>]*?(?:modelName|LensModelName)="([^"]+)""#)
        .captures(xml)
        .or_else(|| re!(r"<LensModelName[^>]*>([^<]+)<").captures(xml))
        .and_then(|c| clean_str(&c[1]));
    Some(Fields { make, model, lens, software: None })
}

/// NCDT 안의 NCTG: [태그 4][형식 2][개수 2][값] (리틀엔디언). 태그 1 = 제조사, 2 = 모델.
fn nikon(payload: &[u8]) -> Fields {
    let none = Fields { make: None, model: None, lens: None, software: None };
    let Some(i) = payload.windows(4).position(|w| w == b"NCTG") else { return none };
    let (mut pos, end) = (i + 8, payload.len());
    let mut got: Vec<(u32, Option<String>)> = Vec::new();
    while pos + 8 <= end && got.len() < 8 {
        let tag = u32::from_le_bytes(payload[pos..pos + 4].try_into().unwrap());
        let fmt = u16::from_le_bytes([payload[pos + 4], payload[pos + 5]]);
        let cnt = u16::from_le_bytes([payload[pos + 6], payload[pos + 7]]) as usize;
        let n = match fmt {
            1 | 2 | 7 => 1,
            3 | 8 => 2,
            4 | 9 => 4,
            5 | 10 => 8,
            _ => break,
        };
        if pos + 8 + n * cnt > end {
            break;
        }
        if fmt == 2 && (1..=3).contains(&tag) {
            let v = &payload[pos + 8..pos + 8 + n * cnt];
            let v = v.split(|c| *c == 0).next().unwrap_or(&[]);
            if let Some(e) = got.iter_mut().find(|x| x.0 == tag) {
                e.1 = clean_b(v);
            } else {
                got.push((tag, clean_b(v)));
            }
        }
        pos += 8 + n * cnt;
    }
    let get = |t: u32| got.iter().find(|x| x.0 == t).and_then(|x| x.1.clone());
    if got.iter().any(|x| x.0 == 1 || x.0 == 2) {
        return Fields { make: get(1), model: get(2), lens: None, software: get(3) };
    }
    let runs: Vec<String> = ascii_runs(payload).into_iter().filter(|r| r.to_ascii_uppercase().starts_with(b"NIKON")).map(latin1).collect();
    if runs.is_empty() {
        return none;
    }
    Fields { make: Some("NIKON".into()), model: Some(if runs.len() > 1 { runs[1].clone() } else { runs[0].clone() }), lens: None, software: None }
}

fn gopro_model(firm: &str) -> Option<&'static str> {
    let c = re!(r"^(HD\d{1,2})\.").captures(firm)?;
    gopro_name(&c[1])
}

fn py_float(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    s.parse::<f64>().ok()
}

/// DJI SRT 첫 구간: 촬영 설정과 위치
pub fn parse_srt(text: &str) -> Map<String, J> {
    let t: String = text.chars().take(4000).collect();
    let mut out = Map::new();
    let f = |pat: &str| -> Option<String> { regex::Regex::new(&format!("(?i){pat}")).ok()?.captures(&t).map(|c| c[1].to_string()) };
    let iso = f(r"\[iso\s*:\s*(\d+)\]").or_else(|| f(r"\bISO\s+(\d+)"));
    let sh = f(r"\[shutter\s*:\s*([\d./]+)\]").or_else(|| f(r"\bSS\s+([\d./]+)"));
    let fnum = f(r"\[fnum\s*:\s*([\d.]+)\]").or_else(|| f(r"\bF/([\d.]+)"));
    let ev = f(r"\[ev\s*:\s*(-?[\d./]+)\]").or_else(|| f(r"\bEV\s+(-?[\d./]+)"));
    let fl = f(r"\[focal_len\s*:\s*([\d.]+)\]");
    let ct = f(r"\[ct\s*:\s*(\d+)\]");
    let mut lat = f(r"\[latitude\s*:\s*(-?[\d.]+)\]");
    let mut lon = f(r"\[longitude\s*:\s*(-?[\d.]+)\]");
    if lat.is_none() {
        if let Some(g) = re!(r"GPS\s*\(\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)").captures(&t) {
            lon = Some(g[1].to_string());
            lat = Some(g[2].to_string());
        }
    }
    let alt = f(r"abs_alt\s*:\s*(-?[\d.]+)");
    // 파이썬은 한 값이라도 읽지 못하면 그 뒤를 모두 건너뛴다
    let _ = (|| -> Option<()> {
        if let Some(iso) = &iso {
            out.insert("iso".into(), json!(iso.parse::<i64>().ok()?));
        }
        if let Some(sh) = &sh {
            out.insert("shutter".into(), json!(sh.strip_suffix(".0").unwrap_or(sh)));
        }
        if let Some(fnum) = &fnum {
            let v = py_float(fnum)?;
            out.insert("aperture".into(), json!(if v >= 10.0 && !fnum.contains('.') { v / 100.0 } else { v }));
        }
        if let Some(ev) = &ev {
            let v = if let Some((a, b)) = ev.split_once('/') {
                let b = py_float(b.split('/').next().unwrap_or(""))?;
                if b == 0.0 {
                    return None;
                }
                py_float(a)? / b
            } else {
                py_float(ev)?
            };
            out.insert("exposure_bias".into(), json!(v));
        }
        if let Some(fl) = &fl {
            let mut v = py_float(fl)?;
            if v >= 100.0 {
                v /= 10.0;
            }
            if (5.0..=600.0).contains(&v) {
                out.insert("focal_length_35mm".into(), json!(v));
            }
        }
        if let Some(ct) = &ct {
            out.insert("color_temperature".into(), json!(ct.parse::<i64>().ok()?));
        }
        if let (Some(lat), Some(lon)) = (&lat, &lon) {
            let (la, lo) = (py_float(lat)?, py_float(lon)?);
            if (-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo) && !(la == 0.0 && lo == 0.0) {
                out.insert("latitude".into(), json!(la));
                out.insert("longitude".into(), json!(lo));
                if let Some(alt) = &alt {
                    out.insert("altitude".into(), json!(py_float(alt)?));
                }
            }
        }
        Some(())
    })();
    out
}

fn sidecar(path: &Path, suffixes: &[&str]) -> Option<std::path::PathBuf> {
    let d = path.parent()?;
    let base = path.file_name()?.to_string_lossy().into_owned();
    let stem = match base.rfind('.') {
        Some(i) if i > 0 => base[..i].to_string(),
        _ => base.clone(),
    };
    let have: Vec<String> = std::fs::read_dir(d).ok()?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    for suffix in suffixes {
        let want = format!("{stem}{suffix}").to_lowercase();
        // 같은 이름(대소문자 무시)이 여럿이면 파이썬 dict 처럼 마지막 것
        if let Some(n) = have.iter().rev().find(|n| n.to_lowercase() == want) {
            let p = d.join(n);
            if let Ok(md) = std::fs::symlink_metadata(&p) {
                if md.is_file() && md.len() <= SIDECAR_MAX {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn read_text(p: &Path, max: usize) -> Option<String> {
    let f = File::open(p).ok()?;
    let mut buf = Vec::new();
    f.take(max as u64 * 4).read_to_end(&mut buf).ok()?;
    Some(decode_ignore(&buf).chars().take(max).collect())
}

fn thm_exif(p: &Path) -> Fields {
    let none = Fields { make: None, model: None, lens: None, software: None };
    let Ok(f) = File::open(p) else { return none };
    let Ok(ex) = exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)) else { return none };
    let s = |tag: exif::Tag| -> Option<String> {
        let fld = ex.get_field(tag, exif::In::PRIMARY)?;
        match &fld.value {
            exif::Value::Ascii(v) => v.first().map(|b| decode_ignore(b)),
            _ => None,
        }
    };
    Fields { make: s(exif::Tag::Make), model: s(exif::Tag::Model), lens: s(exif::Tag::LensModel), software: s(exif::Tag::Software) }
}

/// DJI 데이터 트랙(djmd/dbgi)의 첫 패킷만 꺼낸다
fn dji_sample(path: &Path, stream_index: i64) -> Vec<u8> {
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-v", "error", "-i"]);
    c.arg(path);
    c.args(["-map", &format!("0:{stream_index}"), "-c", "copy", "-frames:d", "1", "-f", "data", "-"]);
    match crate::proc::run(c, Duration::from_secs(20)) {
        Ok(o) => o.stdout.into_iter().take(16384).collect(),
        Err(_) => vec![],
    }
}

struct DjiCodes {
    code: Option<String>,
    proto: Option<String>,
    name: Option<String>,
    strings: Vec<String>,
}

fn dji_codes(sample: &[u8]) -> DjiCodes {
    let strs: Vec<String> = ascii_runs(sample).into_iter().map(latin1).collect();
    let mut code = None;
    static CR: std::sync::OnceLock<fancy_regex::Regex> = std::sync::OnceLock::new();
    let cr = CR.get_or_init(|| fancy_regex::Regex::new(r"(?i)(?<![A-Za-z0-9])(FC\d{3,4}|L[12]D-20c)(?!\d)").unwrap());
    for s in &strs {
        if let Ok(Some(m)) = cr.captures(s) {
            let mut c = m.get(1).unwrap().as_str().to_uppercase();
            if c.starts_with('L') {
                c.pop();
                c.push('C');
            }
            code = Some(c);
            break;
        }
    }
    let named = strs.iter().find_map(|s| {
        re!(r"(?:DJI )?(?:Osmo (?:Action|Pocket|Mobile|360)(?: ?\d+)?(?: \w+)?|Mini ?\d(?: ?(?:Pro|SE))?|Mavic ?\d(?: ?(?:Pro|Classic|Zoom))?|Air ?\d(?:S)?|Avata ?\d?|Neo|Pocket ?\d|Action ?\d+)")
            .find(s)
            .map(|m| m.as_str().to_string())
    });
    let proto = strs.iter().find_map(|s| re!(r"dvtm_([A-Za-z0-9_]+)\.proto").captures(s).map(|c| c[1].to_string()));
    DjiCodes { code, proto, name: named, strings: strs.into_iter().take(12).collect() }
}

/// smta 상자에서 mdln 을 찾는다: [크기 4]["mdln"][글자]
fn samsung_mdln(v: &[u8]) -> Option<String> {
    let mut i = 4;
    while i + 4 <= v.len() {
        if &v[i..i + 4] == b"mdln" {
            let sz = u32::from_be_bytes([v[i - 4], v[i - 3], v[i - 2], v[i - 1]]) as usize;
            let end = if sz >= 8 && i - 4 + sz <= v.len() { i - 4 + sz } else { (i + 4 + 32).min(v.len()) };
            if let Some(t) = clean_b(&v[i + 4..end]) {
                let t = t.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-').to_string();
                if !t.is_empty() {
                    return Some(t);
                }
            }
        }
        i += 1;
    }
    sm_model(v)
}

/// 바이트 속 갤럭시 모델 번호 (SM-S928N, SM-G998B/DS 같은)
fn sm_model(v: &[u8]) -> Option<String> {
    let s = latin1(v);
    re!(r"\bSM-[A-Z]\d{3,4}[A-Z0-9]{0,4}").find(&s).map(|m| m.as_str().to_string())
}

// ---------------------------------------------------------------- 합치기
struct Dev {
    vals: Map<String, J>,
    src: Map<String, J>,
    inferred: Vec<String>,
}

impl Dev {
    fn get(&self, k: &str) -> Option<String> {
        self.vals.get(k).and_then(|v| v.as_str()).map(|s| s.to_string())
    }
    fn setv(&mut self, key: &str, val: Option<String>, why: &str, guess: bool) {
        let Some(v) = val.as_deref().and_then(clean_str) else { return };
        if self.get(key).map(|x| !x.is_empty()).unwrap_or(false) {
            return;
        }
        self.vals.insert(key.into(), J::String(v));
        self.src.insert(key.into(), J::String(why.into()));
        if guess {
            self.inferred.push(key.into());
        }
    }
}

pub fn display(mk: Option<&str>, md: Option<&str>) -> J {
    if let (Some(md), Some(mk)) = (md, mk) {
        if !md.is_empty() && !mk.is_empty() && md.to_lowercase().starts_with(&mk.to_lowercase()) {
            return J::String(md.to_string());
        }
    }
    let parts: Vec<&str> = [mk, md].into_iter().flatten().filter(|x| !x.is_empty()).collect();
    if parts.is_empty() {
        J::Null
    } else {
        J::String(parts.join(" "))
    }
}

/// {"device": {...}, "settings": {...}, "location": {...}|null, "raw": {...}}. 실패한 단계는 건너뛴다.
pub fn collect(path: &Path, info: &J, fmt_l: &Map<String, J>) -> J {
    let streams: Vec<&Map<String, J>> = info.get("streams").and_then(|s| s.as_array()).map(|a| a.iter().filter_map(|x| x.as_object()).collect()).unwrap_or_default();
    let base = path.file_name().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default();
    let mut vals = Map::new();
    for k in ["make", "model", "lens_model", "firmware", "model_code"] {
        vals.insert(k.into(), J::Null);
    }
    let mut dev = Dev { vals, src: Map::new(), inferred: vec![] };
    let mut settings = Map::new();
    let mut loc = J::Null;
    let mut raw_boxes: Vec<String> = vec![];
    let mut raw_strings: Vec<String> = vec![];
    let tag = |k: &str| fmt_l.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string());

    // 1. ffprobe 태그
    dev.setv("make", norm_make(tag("com.apple.quicktime.make").or_else(|| tag("make")).or_else(|| tag("com.android.manufacturer")).as_deref()), "tag", false);
    dev.setv("model", tag("com.apple.quicktime.model").or_else(|| tag("model")).or_else(|| tag("com.android.model")), "tag", false);
    dev.setv("lens_model", tag("com.apple.quicktime.camera.lens_model").or_else(|| tag("lens_model")).or_else(|| tag("lens")), "tag", false);
    dev.setv("firmware", tag("firmware"), "tag", false);

    // 2. 상자
    let bx = scan_boxes(path).unwrap_or_default();
    raw_boxes.extend(bx.boxes.iter().take(60).cloned());
    for (k, v) in &bx.udta {
        let t = if v.len() < 400 { qt_text(v) } else { None };
        if let Some(t) = t {
            if raw_strings.len() < 40 {
                raw_strings.push(format!("udta/{k}: {}", t.chars().take(120).collect::<String>()));
            }
        }
    }
    let ud = |k: &str| bx.ud(k).filter(|v| !v.is_empty());
    if let Some(v) = ud("\u{a9}mak") {
        dev.setv("make", norm_make(qt_text(v).as_deref()), "udta", false);
    }
    if let Some(v) = ud("\u{a9}mod") {
        dev.setv("model", qt_text(v), "udta", false);
    }
    if let Some(v) = ud("CNMN") {
        if let Some(t) = qt_text(v) {
            dev.setv("make", if t.to_lowercase().starts_with("canon") { Some("Canon".into()) } else { None }, "udta CNMN", false);
            dev.setv("model", Some(t), "udta CNMN", false);
        }
    }
    if let Some(v) = ud("CNFV") {
        dev.setv("firmware", qt_text(v), "udta CNFV", false);
    }
    if let Some(v) = ud("NCDT") {
        let n = nikon(v);
        dev.setv("make", norm_make(n.make.as_deref()), "udta NCDT", false);
        dev.setv("model", n.model, "udta NCDT", false);
    }
    if let Some(v) = ud("FIRM") {
        if let Some(fw) = qt_text(v) {
            dev.setv("firmware", Some(fw.clone()), "udta FIRM", false);
            let handler = fmt_l.get("handler_name").map(|h| h.as_str().map(|s| s.to_string()).unwrap_or_else(|| h.to_string())).unwrap_or_default();
            if re!(r"^(HD|H\d|FS|HERO)").is_match(&fw) || handler.to_lowercase().contains("gopro") {
                dev.setv("make", Some("GoPro".into()), "udta FIRM", false);
                dev.setv("model", gopro_model(&fw).map(|s| s.to_string()), "udta FIRM", false);
            }
        }
    }
    // 삼성 갤럭시: udta/smta 안의 mdln (모델 번호, 예 SM-S928N)
    if let Some(v) = ud("smta") {
        if let Some(m) = samsung_mdln(v) {
            dev.setv("make", Some("Samsung".into()), "udta smta", false);
            dev.setv("model", Some(m), "udta smta", false);
        }
    }
    if let Some(v) = ud("LENS") {
        dev.setv("lens_model", qt_text(v), "udta LENS", false);
    }
    for x in &bx.xmp {
        let f = xmp_fields(x);
        dev.setv("make", norm_make(f.make.as_deref()), "XMP", false);
        dev.setv("model", f.model, "XMP", false);
        dev.setv("lens_model", f.lens, "XMP", false);
    }
    for x in &bx.xml {
        if let Some(s) = sony_xml(x) {
            dev.setv("make", norm_make(s.make.as_deref()), "NonRealTimeMeta", false);
            dev.setv("model", s.model, "NonRealTimeMeta", false);
            dev.setv("lens_model", s.lens, "NonRealTimeMeta", false);
        }
    }
    if dev.get("model").is_none() || dev.get("make").is_none() {
        if let Some(s0) = moov_xml(path).as_deref().and_then(sony_xml) {
            dev.setv("make", norm_make(s0.make.as_deref()), "NonRealTimeMeta(moov)", false);
            dev.setv("model", s0.model, "NonRealTimeMeta(moov)", false);
            dev.setv("lens_model", s0.lens, "NonRealTimeMeta(moov)", false);
        }
    }

    // 데이터 트랙 이름/코드로 제조사 확인
    let sget = |s: &Map<String, J>, k: &str| s.get(k).and_then(|v| v.as_str()).map(|x| x.to_string());
    let mut names: Vec<String> = bx.tracks.iter().map(|t| t.name.clone().unwrap_or_default()).collect();
    names.extend(streams.iter().map(|s| s.get("tags").and_then(|t| t.get("handler_name")).map(|h| h.as_str().map(|x| x.to_string()).unwrap_or_else(|| h.to_string())).unwrap_or_default()));
    let mut entries: Vec<String> = bx.tracks.iter().filter_map(|t| t.entry.clone()).collect();
    entries.extend(streams.iter().filter_map(|s| sget(s, "codec_tag_string")));
    raw_boxes.extend(
        bx.tracks
            .iter()
            .take(20)
            .map(|t| format!("track {}: {} / {} / {}", t.index, t.handler.clone().unwrap_or_else(|| "None".into()), t.name.clone().unwrap_or_else(|| "-".into()), t.entry.clone().unwrap_or_else(|| "-".into()))),
    );
    let has_entry = |e: &[&str]| entries.iter().any(|x| e.contains(&x.as_str()));
    if has_entry(&["djmd", "dbgi"]) || names.iter().any(|n| n.to_lowercase().contains("dji")) {
        dev.setv("make", Some("DJI".into()), "데이터 트랙(DJI)", false);
        let idx = streams
            .iter()
            .find(|s| matches!(sget(s, "codec_tag_string").as_deref(), Some("djmd") | Some("dbgi")) && s.get("index").map(|i| !i.is_null()).unwrap_or(false))
            .and_then(|s| s.get("index").and_then(|i| i.as_i64()));
        if let Some(idx) = idx {
            let dj = dji_codes(&dji_sample(path, idx));
            raw_strings.extend(dj.strings.iter().take(8).map(|x| format!("djmd: {}", x.chars().take(80).collect::<String>())));
            let code = dj.code.clone().or(dj.proto.clone());
            if let Some(n) = &dj.name {
                dev.setv("model", Some(n.replacen("DJI ", "", 1)), "djmd 문자열", false);
            }
            if let Some(code) = code {
                dev.vals.insert("model_code".into(), J::String(code.clone()));
                dev.src.insert("model_code".into(), J::String("djmd".into()));
                let friendly = dji_code_name(&code.to_uppercase());
                dev.setv("model", Some(match friendly {
                    Some(f) => format!("{f} ({code})"),
                    None => code.clone(),
                }), "djmd", false);
            }
        }
    } else if has_entry(&["gpmd"]) || names.iter().any(|n| n.to_lowercase().contains("gopro met")) {
        dev.setv("make", Some("GoPro".into()), "데이터 트랙(GoPro)", false);
    } else if has_entry(&["rtmd"]) || names.iter().any(|n| n.to_lowercase().contains("rtmd") || n.to_lowercase().contains("sony")) {
        dev.setv("make", Some("Sony".into()), "데이터 트랙(Sony)", false);
    }

    // 그 밖의 상자 글자 속 갤럭시 모델 번호 (SM-xxxx)
    if dev.get("model").is_none() {
        let hit = bx.udta.iter().filter(|(_, v)| v.len() < 200_000).find_map(|(_, v)| sm_model(v));
        if let Some(m) = hit {
            dev.setv("make", Some("Samsung".into()), "udta 글자", false);
            dev.setv("model", Some(m), "udta 글자", false);
        }
    }

    // 3. 보조 파일
    if let Some(srt) = sidecar(path, &[".srt"]) {
        let p = read_text(&srt, 8000).map(|t| parse_srt(&t)).unwrap_or_default();
        if !p.is_empty() {
            dev.setv("make", Some("DJI".into()), "SRT 보조 파일", false);
            for k in ["iso", "shutter", "aperture", "exposure_bias", "focal_length_35mm", "color_temperature"] {
                if let Some(v) = p.get(k) {
                    settings.insert(k.into(), v.clone());
                }
            }
            if p.contains_key("latitude") {
                loc = json!({"latitude": p["latitude"], "longitude": p["longitude"], "altitude": p.get("altitude").cloned().unwrap_or(J::Null),
                             "source": "DJI SRT 보조 파일"});
            }
            settings.insert("_source".into(), J::String("DJI SRT 보조 파일".into()));
        }
    }
    if let Some(mx) = sidecar(path, &["M01.xml"]) {
        if let Some(s) = read_text(&mx, usize::MAX / 8).as_deref().and_then(sony_xml) {
            dev.setv("make", norm_make(s.make.as_deref()), "소니 XML 보조 파일", false);
            dev.setv("model", s.model, "소니 XML 보조 파일", false);
            dev.setv("lens_model", s.lens, "소니 XML 보조 파일", false);
        }
    }
    if let Some(thm) = sidecar(path, &[".thm"]) {
        let e = thm_exif(&thm);
        dev.setv("make", norm_make(e.make.as_deref()), "THM 보조 파일", false);
        dev.setv("model", e.model, "THM 보조 파일", false);
        dev.setv("lens_model", e.lens, "THM 보조 파일", false);
    }
    if let Some(xf) = sidecar(path, &[".xmp"]) {
        if let Some(t) = read_text(&xf, SIDECAR_MAX as usize) {
            let e = xmp_fields(&t);
            dev.setv("make", norm_make(e.make.as_deref()), "XMP 보조 파일", false);
            dev.setv("model", e.model, "XMP 보조 파일", false);
            dev.setv("lens_model", e.lens, "XMP 보조 파일", false);
        }
    }

    // 4. 파일 이름 (추정)
    if dev.get("make").is_none() {
        if let Some(mk) = filename_make(&base) {
            dev.setv("make", Some(mk.into()), "파일 이름 규칙", true);
        }
    }

    let mk = dev.get("make");
    let mut md = dev.get("model");
    if mk.as_deref() == Some("Sony") {
        if let Some(m) = &md {
            if let Some(n) = sony_name(&m.to_uppercase()) {
                let v = format!("{n} ({m})");
                dev.vals.insert("model".into(), J::String(v.clone()));
                md = Some(v);
            }
        }
    }
    let mut d = dev.vals;
    d.insert("sources".into(), J::Object(dev.src));
    d.insert("inferred".into(), json!(dev.inferred));
    d.insert("display".into(), display(mk.as_deref(), md.as_deref()));
    json!({"device": d, "settings": settings, "location": loc, "raw": {"boxes": raw_boxes, "strings": raw_strings}})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn srt() {
        let p = parse_srt("1\n00:00:00,000 --> 00:00:00,033\n[iso : 100] [shutter : 1/1000.0] [fnum : 280] [ev : 0] [ct : 5500] [focal_len : 240] [latitude: 37.5] [longitude: 127.0] [rel_alt: 1.0 abs_alt: 50.5]");
        assert_eq!(p["iso"], json!(100));
        assert_eq!(p["shutter"], json!("1/1000"));
        assert_eq!(p["aperture"], json!(2.8));
        assert_eq!(p["focal_length_35mm"], json!(24.0));
        assert_eq!(p["latitude"], json!(37.5));
        assert_eq!(p["altitude"], json!(50.5));
    }
    #[test]
    fn big_smta_mdln() {
        // 갤럭시: moov/udta/smta(400KB 썸네일 + mdln) 안의 모델 번호
        let bx = |t: &[u8], body: &[u8]| [&((body.len() + 8) as u32).to_be_bytes()[..], t, body].concat();
        let smta = bx(b"smta", &[&[0u8; 4][..], &bx(b"saut", &[0; 8]), &bx(b"sthm", &vec![0xAB; 408_000]), &bx(b"mdln", b"SM-S948N")].concat());
        let udta = bx(b"udta", &[bx(b"auth", b"    Galaxy S23"), smta].concat());
        let file = [bx(b"ftyp", b"isom    "), bx(b"moov", &udta)].concat();
        let p = std::env::temp_dir().join(format!("vdev_smta_{}.mp4", std::process::id()));
        std::fs::write(&p, &file).unwrap();
        let sc = scan_boxes(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(sc.ud("smta").and_then(|v| samsung_mdln(v)).as_deref(), Some("SM-S948N"));
    }
    #[test]
    fn codes() {
        let d = dji_codes(b"\x00\x01FC3582 something dvtm_mini3.proto DJI Mini 3 Pro");
        assert_eq!(d.code.as_deref(), Some("FC3582"));
        assert_eq!(d.proto.as_deref(), Some("mini3"));
        assert_eq!(d.name.as_deref(), Some("DJI Mini 3 Pro"));
        assert_eq!(norm_make(Some(" SONY ")).as_deref(), Some("Sony"));
        assert_eq!(qt_text(b"\x00\x05\x55\xc4Canon").as_deref(), Some("Canon"));
    }
}
