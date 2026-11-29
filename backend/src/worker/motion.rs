//! 라이브 포토 / 모션 포토 분석 (예전 worker/motion.py). 파일의 정해진 위치(메타데이터)만 읽고, 변환은 하지 않는다.
//!
//! - Apple Live Photo: 사진의 MakerNote 와 짝 MOV 의 QuickTime 메타데이터에 같은 Content Identifier 가 있으면 짝으로 본다.
//! - Android/Samsung Motion Photo: XMP 의 MicroVideo / Container:Directory 가 가리키는 구간에 MP4/MOV(ftyp)가 실제로 있을 때만 인정한다.
//!   삼성의 SEFT 꼬리표(MotionPhoto_Data)는 보조로 읽는다.
//! - 확인하지 못했으면 정지 사진으로만 두고 오류 코드를 남긴다. 어떤 경우에도 색인을 멈추지 않는다.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Instant;

use serde_json::{json, Value as J};
use uuid::Uuid;

use crate::config::Settings;
use crate::db::{Db, RowExt};

/// 2 (0.80.2): HEIC mpvd 상자, HEIC 의 SEFT, XMP 실패 뒤 다른 배치. 다시 볼 것은 HEIC·HEIF 와 이전에 오류가 난 사진만 (디스크를 깨우지 않게).
pub const VERSION: i64 = 2;
const HEAD_BYTES: usize = 2 * 1024 * 1024;
const ITEM_MAX: u64 = 256 * 1024;
const MOV_MAX: u64 = 128 * 1024 * 1024;
const MOOV_MAX: u64 = 16 * 1024 * 1024;
const MAX_BOXES: usize = 4000;
const IMAGE_EXTS: [&str; 5] = [".jpg", ".jpeg", ".heic", ".heif", ".avif"];
const VIDEO_EXTS: [&str; 3] = [".mov", ".mp4", ".m4v"];

const UNSUPPORTED_MOTION_LAYOUT: &str = "UNSUPPORTED_MOTION_LAYOUT";
const INVALID_MOTION_RANGE: &str = "INVALID_MOTION_RANGE";
const METADATA_PARSE_FAILED: &str = "METADATA_PARSE_FAILED";
const PAIRED_VIDEO_NOT_FOUND: &str = "PAIRED_VIDEO_NOT_FOUND";
const IDENTIFIER_MISMATCH: &str = "IDENTIFIER_MISMATCH";

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Motion {
    pub status: Option<&'static str>,
    pub source: Option<&'static str>,
    pub offset: Option<i64>,
    pub length: Option<i64>,
    pub mime: Option<&'static str>,
    pub cid: Option<String>,
    pub still_us: Option<i64>,
    pub error: Option<&'static str>,
}

impl Motion {
    fn err(status: &'static str, e: &'static str) -> Self {
        Motion { status: Some(status), error: Some(e), ..Default::default() }
    }
    fn found(off: i64, len: i64, mime: &'static str, still: Option<i64>) -> Self {
        Motion { status: Some("supported"), source: Some("embedded_range"), offset: Some(off), length: Some(len), mime: Some(mime), still_us: still, ..Default::default() }
    }
}

pub fn wants(rel: &str, kind: &str) -> bool {
    let low = rel.to_lowercase();
    if kind == "image" {
        IMAGE_EXTS.iter().any(|e| low.ends_with(e))
    } else {
        kind == "video" && VIDEO_EXTS.iter().any(|e| low.ends_with(e))
    }
}

pub fn valid_range(offset: i64, length: i64, size: i64) -> bool {
    offset >= 0 && length > 0 && size > 0 && offset.checked_add(length).map(|e| e <= size).unwrap_or(false)
}

fn brand_mime(head: &[u8]) -> Option<&'static str> {
    if head.len() < 12 || &head[4..8] != b"ftyp" {
        return None;
    }
    Some(if &head[8..12] == b"qt  " { "video/quicktime" } else { "video/mp4" })
}

fn read_at(f: &mut File, pos: u64, n: usize) -> std::io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(pos))?;
    let mut buf = Vec::with_capacity(n.min(1 << 20));
    f.by_ref().take(n as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

fn verify(f: &mut File, offset: i64, length: i64, size: i64) -> std::io::Result<Option<&'static str>> {
    if !valid_range(offset, length, size) {
        return Ok(None);
    }
    Ok(brand_mime(&read_at(f, offset as u64, 12)?))
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32)
}
fn be32(b: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64)
}

// ---------------------------------------------------------------- JPEG / ISOBMFF 에서 XMP·Exif 찾기
fn jpeg_segments(head: &[u8]) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let (mut xmp, mut exif) = (None, None);
    if head.len() < 2 || head[..2] != [0xFF, 0xD8] {
        return (None, None);
    }
    let (mut i, n) = (2usize, head.len());
    while i + 4 <= n {
        if head[i] != 0xFF {
            break;
        }
        let m = head[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) {
            i += 2;
            continue;
        }
        if m == 0xDA || m == 0xD9 {
            break;
        }
        let ln = u16::from_be_bytes([head[i + 2], head[i + 3]]) as usize;
        if ln < 2 {
            break;
        }
        let body = &head[(i + 4).min(n)..(i + 2 + ln).min(n)];
        if m == 0xE1 {
            if body.starts_with(b"http://ns.adobe.com/xap/1.0/\x00") && xmp.is_none() {
                xmp = Some(body[29..].to_vec());
            } else if body.starts_with(b"Exif\x00\x00") && exif.is_none() {
                exif = Some(body[6..].to_vec());
            }
        }
        i += 2 + ln;
    }
    (xmp, exif)
}

/// (type, header_len, size)
fn bx(buf: &[u8], pos: usize, end: usize) -> Option<([u8; 4], usize, usize)> {
    if pos + 8 > end {
        return None;
    }
    let mut size = be32(buf, pos)? as u64;
    let typ: [u8; 4] = buf[pos + 4..pos + 8].try_into().ok()?;
    let mut hdr = 8;
    if size == 1 {
        if pos + 16 > end {
            return None;
        }
        size = u64::from_be_bytes(buf[pos + 8..pos + 16].try_into().ok()?);
        hdr = 16;
    } else if size == 0 {
        size = (end - pos) as u64;
    }
    if size < hdr as u64 || pos as u64 + size > end as u64 {
        return None;
    }
    Some((typ, hdr, size as usize))
}

fn heif_items(f: &mut File) -> std::io::Result<(Option<Vec<u8>>, Option<Vec<u8>>)> {
    // meta 상자는 파일 끝에 있을 수 있다 (삼성 HEIC: ftyp·mdat·meta). 앞부분만 보지 않고 파일에서 찾아 읽는다.
    let len = f.metadata()?.len();
    let Some((start, stop)) = find_box(f, 0, len, b"meta")? else { return Ok((None, None)) };
    if stop - start > MOOV_MAX {
        return Ok((None, None));
    }
    let buf = read_at(f, start, (stop - start) as usize)?;
    let (mut pos, end) = (4usize, buf.len());
    let mut infe: Vec<(u64, [u8; 4], String)> = Vec::new();
    let mut iloc: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
    for _ in 0..MAX_BOXES {
        let Some((typ, hdr, size)) = bx(&buf, pos, end) else { break };
        let body = &buf[(pos + hdr).min(end)..(pos + size).min(end)];
        if &typ == b"iinf" && body.len() >= 6 {
            let ver = body[0];
            let (cnt, off) = if ver == 0 { (be16(body, 4).unwrap_or(0) as u64, 6) } else { (be32(body, 4).unwrap_or(0), 8) };
            let mut p = off;
            for _ in 0..cnt.min(2000) {
                let Some(e) = bx(body, p, body.len()) else { break };
                if &e.0 == b"infe" {
                    let x = &body[p + e.1..p + e.2];
                    let v = x.first().copied().unwrap_or(0);
                    if v >= 2 && x.len() >= 12 {
                        let (iid, t, rest) = if v == 2 {
                            (be16(x, 4).unwrap_or(0) as u64, <[u8; 4]>::try_from(&x[8..12]).unwrap(), &x[12..])
                        } else if x.len() >= 14 {
                            (be32(x, 4).unwrap_or(0), <[u8; 4]>::try_from(&x[10..14]).unwrap(), &x[14..])
                        } else {
                            p += e.2;
                            continue;
                        };
                        let mut ct = String::new();
                        if &t == b"mime" {
                            let parts: Vec<&[u8]> = rest.split(|c| *c == 0).collect();
                            if parts.len() > 1 {
                                ct = parts[1].iter().filter(|c| c.is_ascii()).map(|&c| c as char).collect();
                            }
                        }
                        if let Some(ent) = infe.iter_mut().find(|e| e.0 == iid) {
                            ent.1 = t;
                            ent.2 = ct;
                        } else {
                            infe.push((iid, t, ct));
                        }
                    }
                }
                p += e.2;
            }
        } else if &typ == b"iloc" && body.len() >= 8 {
            let ver = body[0];
            let (a, c) = (body[4], body[5]);
            let (osz, lsz, bsz) = ((a >> 4) as usize, (a & 15) as usize, (c >> 4) as usize);
            let isz = if ver == 1 || ver == 2 { (c & 15) as usize } else { 0 };
            let (cnt, mut p) = if ver < 2 { (be16(body, 6).unwrap_or(0) as u64, 8usize) } else { (be32(body, 6).unwrap_or(0), 10usize) };
            let mut rd = |n: usize| -> u64 {
                let mut v = 0u64;
                for k in 0..n {
                    v = (v << 8) | *body.get(p + k).unwrap_or(&0) as u64;
                }
                p += n;
                v
            };
            for _ in 0..cnt.min(2000) {
                let iid = rd(if ver < 2 { 2 } else { 4 });
                let mut cm = 0;
                if ver == 1 || ver == 2 {
                    cm = rd(2) & 15;
                }
                rd(2);
                let base = rd(bsz);
                let ne = rd(2);
                let mut ex = Vec::new();
                for _ in 0..ne.min(16) {
                    if (ver == 1 || ver == 2) && isz > 0 {
                        rd(isz);
                    }
                    let (eo, el) = (rd(osz), rd(lsz));
                    ex.push((base.wrapping_add(eo), el));
                }
                if cm == 0 {
                    iloc.insert(iid, ex);
                }
            }
        }
        pos += size;
    }
    let (mut xmp, mut exif) = (None, None);
    for (iid, t, ct) in &infe {
        let Some(ex) = iloc.get(iid) else { continue };
        if ex.len() != 1 || ex[0].1 == 0 || ex[0].1 > ITEM_MAX {
            continue;
        }
        let is_xmp = t == b"mime" && (ct == "application/rdf+xml" || ct == "application/x-xmp+xml");
        if is_xmp || t == b"Exif" {
            let data = read_at(f, ex[0].0, ex[0].1 as usize)?;
            if is_xmp && xmp.is_none() {
                xmp = Some(data);
            } else if t == b"Exif" && exif.is_none() && data.len() > 8 {
                let off = be32(&data, 0).unwrap_or(u64::MAX) as usize;
                exif = if off < data.len() - 4 { Some(data[4 + off..].to_vec()) } else { None };
            }
        }
    }
    Ok((xmp, exif))
}

// ---------------------------------------------------------------- XMP
pub struct Xmp {
    flags: Vec<(String, String)>,
    items: Vec<Vec<(String, String)>>,
}

impl Xmp {
    fn flag(&self, k: &str) -> Option<&str> {
        self.flags.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

fn item_get<'a>(it: &'a [(String, String)], k: &str) -> Option<&'a str> {
    it.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

pub fn parse_xmp(data: &[u8]) -> Option<Xmp> {
    if data.is_empty() || data.len() as u64 > ITEM_MAX {
        return None;
    }
    let low: Vec<u8> = data.iter().take(200_000).map(|c| c.to_ascii_lowercase()).collect();
    let has = |n: &[u8], hay: &[u8]| hay.windows(n.len()).any(|w| w == n);
    if has(b"<!doctype", &low) || has(b"<!entity", &low[..low.len().min(4096)]) {
        return None;
    }
    let trimmed = {
        let ws = |c: &u8| matches!(*c, 0 | b' ' | b'\t' | b'\r' | b'\n');
        let s = data.iter().position(|c| !ws(c)).unwrap_or(data.len());
        let e = data.iter().rposition(|c| !ws(c)).map(|i| i + 1).unwrap_or(s);
        &data[s..e.max(s)]
    };
    let text = std::str::from_utf8(trimmed).ok()?;
    let doc = roxmltree::Document::parse(text).ok()?;
    let mut flags: Vec<(String, String)> = Vec::new();
    let mut items = Vec::new();
    let set = |flags: &mut Vec<(String, String)>, k: &str, v: &str| {
        if !flags.iter().any(|(n, _)| n == k) {
            flags.push((k.to_string(), v.to_string()));
        }
    };
    for el in doc.root().descendants().filter(|n| n.is_element()) {
        let nm = el.tag_name().name();
        let attrs: Vec<(String, String)> = el.attributes().map(|a| (a.name().to_string(), a.value().to_string())).collect();
        if nm == "Item" && attrs.iter().any(|(k, _)| k == "Semantic" || k == "Mime") {
            items.push(attrs.clone());
        }
        for (k, v) in &attrs {
            set(&mut flags, k, v);
        }
        let leaf = !el.children().any(|c| c.is_element());
        if leaf
            && [
                "MicroVideo",
                "MicroVideoOffset",
                "MicroVideoVersion",
                "MicroVideoPresentationTimestampUs",
                "MotionPhoto",
                "MotionPhotoVersion",
                "MotionPhotoPresentationTimestampUs",
            ]
            .contains(&nm)
        {
            if let Some(t) = el.text().map(|t| t.trim()).filter(|t| !t.is_empty()) {
                set(&mut flags, nm, t);
            }
        }
        if items.len() > 32 {
            break;
        }
    }
    Some(Xmp { flags, items })
}

fn pint(v: Option<&str>) -> Option<i64> {
    v?.trim().parse::<i64>().ok()
}

fn from_xmp(f: &mut File, x: &Xmp, size: i64) -> std::io::Result<Option<Motion>> {
    let micro = x.flag("MicroVideo") == Some("1");
    let motion = x.flag("MotionPhoto") == Some("1");
    if !micro && !motion {
        return Ok(None);
    }
    let ts = pint(if motion { x.flag("MotionPhotoPresentationTimestampUs") } else { x.flag("MicroVideoPresentationTimestampUs") });
    let still = ts.filter(|t| *t >= 0);
    let mut cands: Vec<(i64, i64)> = Vec::new();
    let vid = x
        .items
        .iter()
        .position(|it| item_get(it, "Semantic") == Some("MotionPhoto"))
        .or_else(|| x.items.iter().position(|it| item_get(it, "Mime").unwrap_or("").starts_with("video/")));
    if let Some(idx) = vid {
        let it = &x.items[idx];
        let Some(ln) = pint(item_get(it, "Length")).filter(|l| *l > 0) else { return Ok(Some(Motion::err("unsupported", INVALID_MOTION_RANGE))) };
        let after: i64 = x.items[idx + 1..].iter().map(|it| pint(item_get(it, "Length")).unwrap_or(0) + pint(item_get(it, "Padding")).unwrap_or(0)).sum();
        let pad = pint(item_get(it, "Padding")).unwrap_or(0);
        for gap in [after, after + pad] {
            cands.push((size - gap - ln, ln));
        }
    } else if micro {
        let Some(mo) = pint(x.flag("MicroVideoOffset")).filter(|m| *m > 0) else { return Ok(Some(Motion::err("unsupported", INVALID_MOTION_RANGE))) };
        cands.push((size - mo, mo));
    } else {
        return Ok(Some(Motion::err("unsupported", UNSUPPORTED_MOTION_LAYOUT)));
    }
    for (off, ln) in cands {
        if let Some(mime) = verify(f, off, ln, size)? {
            return Ok(Some(Motion::found(off, ln, mime, still)));
        }
    }
    Ok(Some(Motion::err("unsupported", INVALID_MOTION_RANGE)))
}

/// HEIC 모션포토: 파일 맨 위 상자들 가운데 'mpvd' 안에 MP4 가 통째로 들어 있다.
fn from_mpvd(f: &mut File, size: i64) -> std::io::Result<Option<Motion>> {
    let (mut pos, size_u) = (0u64, size.max(0) as u64);
    for _ in 0..MAX_BOXES.min(256) {
        if pos + 8 > size_u {
            break;
        }
        let h = read_at(f, pos, 16)?;
        if h.len() < 8 {
            break;
        }
        let mut bsz = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
        let mut hdr = 8u64;
        if bsz == 1 {
            if h.len() < 16 {
                break;
            }
            bsz = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        } else if bsz == 0 {
            bsz = size_u - pos;
        }
        if bsz < hdr || pos + bsz > size_u {
            break;
        }
        if &h[4..8] == b"mpvd" {
            let (off, ln) = ((pos + hdr) as i64, (bsz - hdr) as i64);
            return Ok(Some(match verify(f, off, ln, size)? {
                Some(mime) => Motion::found(off, ln, mime, None),
                None => Motion::err("unsupported", INVALID_MOTION_RANGE),
            }));
        }
        pos += bsz;
    }
    Ok(None)
}

/// 삼성 꼬리표: ... [동영상 블록] SEFH [항목 목록] [목록 크기 u32le] SEFT
fn from_seft(f: &mut File, size: i64) -> std::io::Result<Option<Motion>> {
    if size < 64 {
        return Ok(None);
    }
    let tail = read_at(f, size as u64 - 8, 8)?;
    if tail.len() < 8 || &tail[4..] != b"SEFT" {
        return Ok(None);
    }
    let dsz = u32::from_le_bytes(tail[..4].try_into().unwrap()) as i64;
    let sefh = size - 8 - dsz;
    if !(12..=4096).contains(&dsz) || sefh < 0 {
        return Ok(Some(Motion::err("unsupported", UNSUPPORTED_MOTION_LAYOUT)));
    }
    let d = read_at(f, sefh as u64, dsz as usize)?;
    if d.len() < 12 || &d[..4] != b"SEFH" {
        return Ok(Some(Motion::err("unsupported", UNSUPPORTED_MOTION_LAYOUT)));
    }
    let cnt = u32::from_le_bytes(d[8..12].try_into().unwrap());
    for k in 0..cnt.min(32) as usize {
        let Some(e) = d.get(12 + 12 * k..24 + 12 * k) else { break };
        let back = u32::from_le_bytes(e[4..8].try_into().unwrap()) as i64;
        let ln = u32::from_le_bytes(e[8..12].try_into().unwrap()) as i64;
        let start = sefh - back;
        if start < 0 || ln < 8 || start + ln > size {
            continue;
        }
        let blk = read_at(f, start as u64, ln.min(64) as usize)?;
        if blk.len() < 8 {
            continue;
        }
        let nl = u32::from_le_bytes(blk[4..8].try_into().unwrap()) as usize;
        if nl > 40 || blk.get(8..8 + nl) != Some(&b"MotionPhoto_Data"[..]) {
            continue;
        }
        let (off, vl) = (start + 8 + nl as i64, ln - 8 - nl as i64);
        return Ok(Some(match verify(f, off, vl, size)? {
            Some(mime) => Motion::found(off, vl, mime, None),
            None => Motion::err("unsupported", INVALID_MOTION_RANGE),
        }));
    }
    Ok(None)
}

// ---------------------------------------------------------------- Apple: Exif MakerNote 의 Content Identifier
fn uuid_like(s: &str) -> bool {
    re!(r"^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$").is_match(s)
}

struct Bo(bool); // true = little endian

impl Bo {
    fn u16(&self, b: &[u8], i: usize) -> Option<u32> {
        let x: [u8; 2] = b.get(i..i + 2)?.try_into().ok()?;
        Some(if self.0 { u16::from_le_bytes(x) } else { u16::from_be_bytes(x) } as u32)
    }
    fn u32(&self, b: &[u8], i: usize) -> Option<usize> {
        let x: [u8; 4] = b.get(i..i + 4)?.try_into().ok()?;
        Some(if self.0 { u32::from_le_bytes(x) } else { u32::from_be_bytes(x) } as usize)
    }
}

/// IFD 항목: tag -> (type, count, value_offset_pos)
fn tiff_ifd(t: &[u8], off: usize, bo: &Bo) -> HashMap<u32, (u32, usize, usize)> {
    let mut out = HashMap::new();
    if off + 2 > t.len() {
        return out;
    }
    let n = bo.u16(t, off).unwrap_or(0) as usize;
    for i in 0..n.min(512) {
        let p = off + 2 + 12 * i;
        if p + 12 > t.len() {
            break;
        }
        let (Some(tag), Some(typ), Some(cnt)) = (bo.u16(t, p), bo.u16(t, p + 2), bo.u32(t, p + 4)) else { break };
        out.insert(tag, (typ, cnt, p + 8));
    }
    out
}

fn apple_cid_from_exif(exif: &[u8]) -> Option<String> {
    if exif.len() < 16 || !(exif[..2] == *b"II" || exif[..2] == *b"MM") {
        return None;
    }
    let bo = Bo(&exif[..2] == b"II");
    let ifd0 = tiff_ifd(exif, bo.u32(exif, 4)?, &bo);
    let e = ifd0.get(&0x8769)?;
    let exif_ifd = tiff_ifd(exif, bo.u32(exif, e.2)?, &bo);
    let &(_t, cnt, vp) = exif_ifd.get(&0x927C)?;
    let note: &[u8] = if cnt > 4 {
        let mo = bo.u32(exif, vp)?;
        exif.get(mo..mo.checked_add(cnt)?.min(exif.len()))?
    } else {
        exif.get(vp..(vp + cnt).min(exif.len()))?
    };
    if !note.starts_with(b"Apple iOS\x00") || note.len() < 20 {
        return None;
    }
    let nbo = Bo(&note[12..14] != b"MM");
    let ifd = tiff_ifd(note, 14, &nbo);
    let &(typ, cnt, vp) = ifd.get(&0x0011)?;
    if typ != 2 || !(1..128).contains(&cnt) {
        return None;
    }
    let rel = if cnt > 4 { Some(nbo.u32(note, vp)?) } else { None };
    for base in [0usize, 14] {
        let raw = match rel {
            None => note.get(vp..(vp + cnt).min(note.len())).unwrap_or(&[]),
            Some(r) => note.get((base + r).min(note.len())..(base + r + cnt).min(note.len())).unwrap_or(&[]),
        };
        let s: String = raw.split(|c| *c == 0).next().unwrap_or(&[]).iter().filter(|c| c.is_ascii()).map(|&c| c as char).collect();
        if uuid_like(&s) {
            return Some(s.to_uppercase());
        }
    }
    None
}

// ---------------------------------------------------------------- Apple: MOV 의 QuickTime 메타데이터
const CID_KEY: &[u8] = b"com.apple.quicktime.content.identifier";

fn find_box(f: &mut File, start: u64, end: u64, want: &[u8; 4]) -> std::io::Result<Option<(u64, u64)>> {
    let mut pos = start;
    for _ in 0..MAX_BOXES {
        if pos + 8 > end {
            return Ok(None);
        }
        let h = read_at(f, pos, 16)?;
        if h.len() < 8 {
            return Ok(None);
        }
        let mut size = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
        let typ = &h[4..8];
        let mut hdr = 8;
        if size == 1 && h.len() >= 16 {
            size = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        } else if size == 0 {
            size = end - pos;
        }
        if size < hdr || pos.saturating_add(size) > end {
            return Ok(None);
        }
        if typ == want {
            return Ok(Some((pos + hdr, pos + size)));
        }
        pos += size;
    }
    Ok(None)
}

fn mov_cid(f: &mut File, size: u64) -> std::io::Result<Option<String>> {
    let Some(moov) = find_box(f, 0, size, b"moov")? else { return Ok(None) };
    if moov.1 - moov.0 > MOOV_MAX {
        return Ok(None);
    }
    let udta = find_box(f, moov.0, moov.1, b"udta")?;
    for parent in [Some(moov), udta].into_iter().flatten() {
        let Some(meta) = find_box(f, parent.0, parent.1, b"meta")? else { continue };
        let peek = read_at(f, meta.0, 8)?;
        let start = if peek.len() >= 8 && &peek[4..8] == b"hdlr" { meta.0 } else { meta.0 + 4 };
        let keys = find_box(f, start, meta.1, b"keys")?;
        let ilst = find_box(f, start, meta.1, b"ilst")?;
        let (Some(keys), Some(ilst)) = (keys, ilst) else { continue };
        if keys.1 - keys.0 > 65536 || ilst.1 - ilst.0 > 65536 {
            continue;
        }
        let kb = read_at(f, keys.0, (keys.1 - keys.0) as usize)?;
        if kb.len() < 8 {
            continue;
        }
        let n = be32(&kb, 4).unwrap_or(0);
        let (mut p, mut index) = (8usize, 0u64);
        for i in 1..=n.min(256) {
            if p + 8 > kb.len() {
                break;
            }
            let ksz = be32(&kb, p).unwrap_or(0) as usize;
            if ksz < 8 || p + ksz > kb.len() {
                break;
            }
            if &kb[p + 8..p + ksz] == CID_KEY {
                index = i;
                break;
            }
            p += ksz;
        }
        if index == 0 {
            continue;
        }
        let lb = read_at(f, ilst.0, (ilst.1 - ilst.0) as usize)?;
        let mut p = 0usize;
        while p + 8 <= lb.len() {
            let sz = be32(&lb, p).unwrap_or(0) as usize;
            let idx = be32(&lb, p + 4).unwrap_or(0);
            if sz < 8 || p + sz > lb.len() {
                break;
            }
            if idx == index {
                let d = &lb[p + 8..p + sz];
                if d.len() > 16 && &d[4..8] == b"data" {
                    let s: String = d[16..].split(|c| *c == 0).next().unwrap_or(&[]).iter().filter(|c| c.is_ascii()).map(|&c| c as char).collect();
                    if uuid_like(&s) {
                        return Ok(Some(s.to_uppercase()));
                    }
                }
            }
            p += sz;
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------- 진입점
fn analyze_inner(path: &Path, kind: &str, size: i64) -> std::io::Result<Motion> {
    let mut f = File::open(path)?;
    if kind == "video" {
        if size as u64 > MOV_MAX {
            return Ok(Motion::default());
        }
        let head = read_at(&mut f, 0, 12)?;
        let mime = brand_mime(&head);
        return Ok(Motion { cid: mov_cid(&mut f, size.max(0) as u64)?, mime, ..Default::default() });
    }
    let head = read_at(&mut f, 0, HEAD_BYTES)?;
    let jpeg = head.len() >= 2 && head[..2] == [0xFF, 0xD8];
    let (xmp, exif) = if jpeg {
        jpeg_segments(&head)
    } else if head.len() >= 8 && &head[4..8] == b"ftyp" {
        heif_items(&mut f)?
    } else {
        return Ok(Motion::default());
    };
    let cid = exif.as_deref().and_then(apple_cid_from_exif);
    let mut res = None;
    if let Some(x) = xmp.as_deref().filter(|x| !x.is_empty()) {
        match parse_xmp(x) {
            None => {
                let has = |n: &[u8]| x.windows(n.len()).any(|w| w == n);
                if has(b"MotionPhoto") || has(b"MicroVideo") {
                    res = Some(Motion::err("error", METADATA_PARSE_FAILED));
                }
            }
            Some(p) => res = from_xmp(&mut f, &p, size)?,
        }
    }
    // 0.80.2: XMP 로 못 찾았거나(없음·구간 틀림) HEIC 이면 다른 배치도 본다.
    // HEIC 모션포토(구글 규격·삼성)는 영상을 맨 위 'mpvd' 상자에 둔다. 삼성 SEFT 꼬리표는 JPEG 뿐 아니라 HEIC 에도 붙는다.
    let ok = |r: &Option<Motion>| r.as_ref().map(|m| m.status == Some("supported")).unwrap_or(false);
    if !ok(&res) && !jpeg {
        if let Some(m) = from_mpvd(&mut f, size)? {
            if m.status == Some("supported") || res.is_none() {
                res = Some(m);
            }
        }
    }
    if !ok(&res) {
        if let Some(m) = from_seft(&mut f, size)? {
            if m.status == Some("supported") || res.is_none() {
                res = Some(m);
            }
        }
    }
    let mut res = res.unwrap_or_default();
    res.cid = cid;
    Ok(res)
}

/// 한 파일을 분석한다. 오류를 밖으로 내지 않는다 (색인은 계속되어야 한다).
pub fn analyze(path: &Path, kind: &str, size: i64) -> Motion {
    match std::panic::catch_unwind(|| analyze_inner(path, kind, size)) {
        Ok(Ok(m)) => m,
        Ok(Err(_)) => Motion::err("error", "IO_ERROR"),
        Err(_) => {
            tracing::warn!("motion analyze failed (panic)");
            Motion::err("error", METADATA_PARSE_FAILED)
        }
    }
}

// ---------------------------------------------------------------- DB: 저장과 짝짓기
/// 이 자산이 들어 있는 라이브 포토 연결(사진 쪽이든 MOV 쪽이든)을 푼다
pub async fn unlink(conn: &Db, asset_id: Uuid) -> anyhow::Result<()> {
    let rows = conn
        .q("SELECT id, motion_asset_id FROM assets WHERE motion_source = 'sidecar_file' AND (id = %s OR motion_asset_id = %s)", crate::args![asset_id, asset_id])
        .await?;
    for r in &rows {
        conn.exec(
            "UPDATE assets SET motion_asset_id = NULL, motion_source = NULL, motion_status = NULL, motion_pairing = NULL, \
             motion_mime = NULL, motion_error = NULL WHERE id = %s",
            crate::args![r.uuid(0)],
        )
        .await?;
        if let Some(vid) = r.ouuid(1) {
            conn.exec("UPDATE assets SET motion_hidden = false WHERE id = %s", crate::args![vid]).await?;
        }
    }
    conn.exec("UPDATE assets SET motion_hidden = false WHERE id = %s", crate::args![asset_id]).await?;
    Ok(())
}

/// 분석 결과를 저장하고, 짝(라이브 포토)을 다시 맞춘다 (멱등)
pub async fn store(conn: &Db, asset_id: Uuid, m: &Motion) -> anyhow::Result<()> {
    unlink(conn, asset_id).await?;
    let pairing = if m.status == Some("supported") && m.source == Some("embedded_range") { Some("high") } else { None };
    conn.exec(
        "UPDATE assets SET motion_version = %s, motion_status = %s, motion_source = %s, motion_offset = %s, motion_length = %s, \
         motion_mime = %s, motion_cid = %s, motion_still_us = %s, motion_error = %s, motion_pairing = %s, motion_asset_id = NULL WHERE id = %s",
        crate::args![VERSION, m.status, m.source, m.offset, m.length, m.mime, m.cid.clone(), m.still_us, m.error, pairing, asset_id],
    )
    .await?;
    link(conn, asset_id).await
}

/// Content Identifier 가 같은 (사진 1장, MOV 1개) 쌍을 같은 폴더 안에서 연결한다
pub async fn link(conn: &Db, asset_id: Uuid) -> anyhow::Result<()> {
    let Some(row) = conn.q1("SELECT source_key, folder_id, motion_cid FROM assets WHERE id = %s", crate::args![asset_id]).await? else { return Ok(()) };
    let Some(cid) = row.os(2).filter(|c| !c.is_empty()) else { return Ok(()) };
    let rows = conn
        .q(
            "SELECT id, media_type, motion_source FROM assets WHERE source_key = %s AND folder_id = %s AND motion_cid = %s \
             AND status IN ('active', 'processing') AND motion_version IS NOT NULL",
            crate::args![row.s(0), row.oi64(1), cid],
        )
        .await?;
    let imgs: Vec<&tokio_postgres::Row> = rows.iter().filter(|r| r.s(1) == "image").collect();
    let vids: Vec<Uuid> = rows.iter().filter(|r| r.s(1) == "video").map(|r| r.uuid(0)).collect();
    if imgs.len() == 1 && vids.len() == 1 && imgs[0].os(2).is_none() {
        let (img, vid) = (imgs[0].uuid(0), vids[0]);
        let mime = conn.q1("SELECT motion_mime FROM assets WHERE id = %s", crate::args![vid]).await?.and_then(|r| r.os(0));
        conn.exec(
            "UPDATE assets SET motion_asset_id = %s, motion_source = 'sidecar_file', motion_status = 'supported', \
             motion_pairing = 'high', motion_mime = %s, motion_error = NULL WHERE id = %s",
            crate::args![vid, mime, img],
        )
        .await?;
        conn.exec("UPDATE assets SET motion_hidden = true WHERE id = %s", crate::args![vid]).await?;
    } else if imgs.len() == 1 && vids.is_empty() {
        conn.exec("UPDATE assets SET motion_error = %s WHERE id = %s AND motion_status IS NULL", crate::args![PAIRED_VIDEO_NOT_FOUND, imgs[0].uuid(0)]).await?;
    } else if imgs.len() > 1 || vids.len() > 1 {
        let ids: Vec<Uuid> = imgs.iter().map(|r| r.uuid(0)).collect();
        conn.exec("UPDATE assets SET motion_error = %s WHERE id = ANY(%s) AND motion_status IS NULL", crate::args![IDENTIFIER_MISMATCH, ids]).await?;
    }
    Ok(())
}

/// 아직 분석하지 않은(또는 예전 규칙으로 분석한) 사진/동영상을 차례로 분석한다
pub async fn scan_pending(conn: &Db, settings: &Settings, stop: &super::Stop, budget: f64, batch: i64) -> anyhow::Result<J> {
    let t0 = Instant::now();
    let mut done = 0;
    while t0.elapsed().as_secs_f64() < budget && !stop.is_set() {
        let rows = conn
            .q(
                "SELECT id, source_key, relative_path, media_type, file_size, mtime_ns FROM assets \
                 WHERE (motion_version IS NULL OR (motion_version < %s AND media_type = 'image' AND motion_status IS DISTINCT FROM 'supported' \
                        AND (motion_error IS NOT NULL OR lower(relative_path) ~ '\\.(heic|heif)$'))) AND status IN ('active', 'processing') \
                 AND media_type IN ('image', 'video') ORDER BY effective_time DESC NULLS LAST, id LIMIT %s",
                crate::args![VERSION, batch],
            )
            .await?;
        if rows.is_empty() {
            break;
        }
        let mut progressed = false;
        for r in &rows {
            let (aid, skey, rel, kind, fsize, mtime) = (r.uuid(0), r.s(1), r.s(2), r.s(3), r.oi64(4), r.oi64(5));
            let mut m = Motion::default();
            if wants(&rel, &kind) {
                let full = settings.sources.iter().find(|s| s.key == skey).and_then(|s| super::full_path(s, &rel).ok());
                let st = full.as_ref().and_then(|p| std::fs::symlink_metadata(p).ok());
                if let (Some(full), Some(st)) = (full, st) {
                    if (Some(st.len() as i64), Some(super::mtime_ns(&st))) == (fsize, mtime) {
                        let size = st.len() as i64;
                        let k = kind.clone();
                        m = tokio::task::spawn_blocking(move || analyze(&full, &k, size)).await?;
                    } else {
                        continue; // 바뀌는 중이다. 재색인이 분석한다.
                    }
                }
            }
            store(conn, aid, &m).await?;
            done += 1;
            progressed = true;
        }
        if !progressed {
            break; // 모두 바뀌는 중 (파이썬은 같은 묶음을 계속 다시 읽었다)
        }
    }
    // 예전에 위 경쟁으로 짝이 빠진 것을 다시 맞춘다 (DB 만 읽는다)
    let lost = conn
        .q(
            "SELECT i.id FROM assets i WHERE i.media_type = 'image' AND i.motion_cid IS NOT NULL AND i.motion_source IS NULL AND i.status IN ('active', 'processing') AND EXISTS (SELECT 1 FROM assets v WHERE v.source_key = i.source_key AND v.folder_id = i.folder_id AND v.motion_cid = i.motion_cid AND v.media_type = 'video' AND v.status IN ('active', 'processing') AND v.motion_version IS NOT NULL)",
            crate::args![],
        )
        .await?;
    for r in &lost {
        link(conn, r.uuid(0)).await?;
    }
    Ok(json!({"analyzed": done}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// 갤럭시 HEIC 배치: meta 상자가 큰 mdat 뒤(앞 2MB 밖)에 있어도 짝 식별자를 읽는다.
    #[test]
    fn heic_meta_after_head() {
        use crate::livemotion::{mkbox, tiff_set_apple_makernote};
        let id = "00000000-1111-4000-8000-0123456789AB";
        // IFD0 { ExifIFD -> 빈 IFD }
        let tiff = b"II*\0\x08\0\0\0\x01\0i\x87\x04\0\x01\0\0\0\x1a\0\0\0\0\0\0\0\0\0\0\0\0\0";
        let mut exif = vec![0u8; 4];
        exif.extend(tiff_set_apple_makernote(tiff, id).unwrap());
        let mut data = mkbox("ftyp", b"heic\0\0\0\0");
        data.extend(mkbox("mdat", &vec![0u8; HEAD_BYTES + 100]));
        let at = data.len() as u32 + 8;
        data.extend(mkbox("mdat", &exif));
        let infe = mkbox("infe", b"\x02\0\0\0\0\x01\0\0Exif\0");
        let iinf = mkbox("iinf", &[&b"\0\0\0\0\0\x01"[..], &infe].concat());
        let iloc = [&b"\0\0\0\0D\0\0\x01\0\x01\0\0\0\x01"[..], &at.to_be_bytes(), &(exif.len() as u32).to_be_bytes()].concat();
        data.extend(mkbox("meta", &[vec![0u8; 4], iinf, mkbox("iloc", &iloc)].concat()));
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(&data).unwrap();
        assert_eq!(analyze(f.path(), "image", data.len() as i64).cid.as_deref(), Some(id));
    }

    fn jpeg_with_xmp(xmp: &str, video: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        let mut body = b"http://ns.adobe.com/xap/1.0/\x00".to_vec();
        body.extend_from_slice(xmp.as_bytes());
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x02, 0x00, 0xFF, 0xD9]);
        out.extend_from_slice(video);
        out
    }

    #[test]
    fn microvideo() {
        let mut vid = vec![0, 0, 0, 20];
        vid.extend_from_slice(b"ftypmp42");
        vid.extend_from_slice(&[0u8; 100]);
        let xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" GCamera:MicroVideo="1" GCamera:MicroVideoOffset="{}" GCamera:MicroVideoPresentationTimestampUs="1500"/></rdf:RDF></x:xmpmeta>"#,
            vid.len()
        );
        let data = jpeg_with_xmp(&xmp, &vid);
        let p = std::env::temp_dir().join("motion-test.jpg");
        std::fs::File::create(&p).unwrap().write_all(&data).unwrap();
        let m = analyze(&p, "image", data.len() as i64);
        assert_eq!(m.status, Some("supported"));
        assert_eq!(m.offset, Some((data.len() - vid.len()) as i64));
        assert_eq!(m.still_us, Some(1500));
        assert_eq!(m.mime, Some("video/mp4"));
    }

    #[test]
    fn heic_mpvd_box() {
        let bx = |t: &[u8], body: &[u8]| { let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec(); b.extend_from_slice(t); b.extend_from_slice(body); b };
        let mut vid = vec![0, 0, 0, 20];
        vid.extend_from_slice(b"ftypisom");
        vid.extend_from_slice(&[0u8; 200]);
        let mut data = bx(b"ftyp", b"heic\0\0\0\0mif1heic");
        data.extend(bx(b"meta", &[0u8; 40]));
        data.extend(bx(b"mdat", &[7u8; 300]));
        let off = data.len() + 8;
        data.extend(bx(b"mpvd", &vid));
        let p = std::env::temp_dir().join("motion-test-mpvd.heic");
        std::fs::File::create(&p).unwrap().write_all(&data).unwrap();
        let m = analyze(&p, "image", data.len() as i64);
        assert_eq!(m.status, Some("supported"));
        assert_eq!(m.offset, Some(off as i64));
        assert_eq!(m.length, Some(vid.len() as i64));
        // mpvd 가 없는 HEIC 는 그대로 정지 사진
        let plain: Vec<u8> = data[..off - 8].to_vec();
        std::fs::File::create(&p).unwrap().write_all(&plain).unwrap();
        assert_eq!(analyze(&p, "image", plain.len() as i64).status, None);
    }
}
