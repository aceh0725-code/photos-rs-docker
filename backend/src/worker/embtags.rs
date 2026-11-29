//! 사진 파일에 들어 있는 키워드 읽기 (XMP dc:subject, IPTC 2:25, Windows XPKeywords). 파일 앞부분만 읽고 원본은 쓰지 않는다.
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

use serde_json::{json, Value as J};

use super::Stop;
use crate::config::Settings;
use crate::db::{Db, RowExt};

pub const VERSION: i64 = 1;
const HEAD_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TAGS: usize = 50;
const MAX_LEN: usize = 60;
const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

fn clean(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for t in items {
        let t: String = t.chars().filter(|c| !((*c as u32) < 0x20 || *c as u32 == 0x7f)).collect();
        let t = t.trim().trim_start_matches('#').trim().to_string();
        if t.is_empty() || t.chars().count() > MAX_LEN || !seen.insert(t.to_lowercase()) {
            continue;
        }
        out.push(t);
        if out.len() >= MAX_TAGS {
            break;
        }
    }
    out
}

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if from >= h.len() {
        return None;
    }
    h[from..].windows(n.len()).position(|w| w == n).map(|p| p + from)
}

fn xmp_tags(head: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(s) = find(head, b"<x:xmpmeta", i) {
        let Some(e) = find(head, b"</x:xmpmeta>", s) else { break };
        let end = e + b"</x:xmpmeta>".len();
        i = end;
        let Ok(txt) = std::str::from_utf8(&head[s..end]) else { continue };
        let Ok(doc) = roxmltree::Document::parse(txt) else { continue };
        // Bag 먼저, 그다음 Seq (파이썬 findall 두 번과 같은 순서)
        for kind in ["Bag", "Seq"] {
            for subj in doc.descendants().filter(|n| n.has_tag_name((NS_DC, "subject"))) {
                for c in subj.children().filter(|n| n.has_tag_name((NS_RDF, kind))) {
                    for li in c.children().filter(|n| n.has_tag_name((NS_RDF, "li"))) {
                        if let Some(t) = li.text() {
                            if !t.is_empty() {
                                out.push(t.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn be16(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize)
}

fn be32(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

/// JPEG APP13 (Photoshop 3.0) 안 8BIM 0x0404 의 IPTC 레코드 2, 데이터셋 25 (Keywords)
fn iptc_tags(head: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    if !head.starts_with(b"\xff\xd8") {
        return out;
    }
    let n = head.len();
    let mut i = 2;
    while i + 4 <= n && head[i] == 0xFF {
        let mk = head[i + 1];
        if mk == 0xD8 || mk == 0x01 || (0xD0..=0xD7).contains(&mk) {
            i += 2;
            continue;
        }
        if mk == 0xDA {
            break;
        }
        let Some(ln) = be16(head, i + 2) else { break };
        let seg = &head[(i + 4).min(n)..(i + 2 + ln).min(n).max((i + 4).min(n))];
        if mk == 0xED && seg.starts_with(b"Photoshop 3.0\x00") {
            let mut p = 14;
            while p + 12 <= seg.len() && &seg[p..p + 4] == b"8BIM" {
                let Some(rid) = be16(seg, p + 4) else { break };
                let nl = seg[p + 6] as usize;
                let mut p2 = p + 7 + nl;
                if (1 + nl) % 2 == 1 {
                    p2 += 1;
                }
                let Some(size) = be32(seg, p2) else { break };
                let ds = (p2 + 4).min(seg.len());
                let data = &seg[ds..(p2 + 4 + size).min(seg.len()).max(ds)];
                if rid == 0x0404 {
                    let mut q = 0;
                    while q + 5 <= data.len() && data[q] == 0x1C {
                        let (rec, dset) = (data[q + 1], data[q + 2]);
                        let l = be16(data, q + 3).unwrap_or(0);
                        if rec == 2 && dset == 25 {
                            let a = (q + 5).min(data.len());
                            let b = (q + 5 + l).min(data.len());
                            out.push(String::from_utf8_lossy(&data[a..b]).to_string());
                        }
                        q += 5 + l;
                    }
                }
                p = p2 + 4 + size + (size % 2);
            }
        }
        i += 2 + ln;
    }
    out
}

/// Windows 탐색기가 쓰는 EXIF XPKeywords (UTF-16LE, 세미콜론 구분)
fn xp_tags(path: &Path) -> Vec<String> {
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    let mut r = std::io::BufReader::new(f);
    let Ok(ex) = exif::Reader::new().read_from_container(&mut r) else { return vec![] };
    let Some(field) = ex.get_field(exif::Tag(exif::Context::Tiff, 0x9C9E), exif::In::PRIMARY) else { return vec![] };
    let s = match &field.value {
        exif::Value::Byte(b) | exif::Value::Undefined(b, _) => {
            let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&u).replace('\u{fffd}', "")
        }
        exif::Value::Ascii(v) => v.iter().map(|x| String::from_utf8_lossy(x).to_string()).collect::<Vec<_>>().join(""),
        _ => return vec![],
    };
    if s.is_empty() {
        return vec![];
    }
    s.split(';').map(|x| x.to_string()).collect()
}

pub fn read_tags(path: &Path) -> std::io::Result<Vec<String>> {
    let mut head = Vec::new();
    std::fs::File::open(path)?.take(HEAD_BYTES).read_to_end(&mut head)?;
    let mut tags = xmp_tags(&head);
    tags.extend(iptc_tags(&head));
    if tags.is_empty() {
        tags = xp_tags(path);
    }
    Ok(clean(tags))
}

/// 아직 읽지 않았거나 파일이 바뀐 사진의 내장 키워드를 읽는다
pub async fn scan_pending(conn: &Db, settings: &Settings, stop: &Stop, budget: f64, batch: i64) -> anyhow::Result<J> {
    let t0 = Instant::now();
    let mut done = 0i64;
    while t0.elapsed().as_secs_f64() < budget && !stop.is_set() {
        let rows = conn
            .q(
                "SELECT a.id, a.source_key, a.relative_path, a.file_size, a.mtime_ns FROM assets a LEFT JOIN asset_embedded_tags e ON e.asset_id = a.id \
                 WHERE a.media_type = 'image' AND a.status IN ('active', 'processing') AND (e.asset_id IS NULL OR e.version < %s \
                 OR e.file_size IS DISTINCT FROM a.file_size OR e.mtime_ns IS DISTINCT FROM a.mtime_ns) \
                 ORDER BY a.effective_time DESC NULLS LAST, a.id LIMIT %s",
                crate::args![VERSION, batch],
            )
            .await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            if stop.is_set() || t0.elapsed().as_secs_f64() >= budget {
                return Ok(json!({"read": done}));
            }
            let (aid, skey, rel, fsize, mtime) = (row.uuid(0), row.s(1), row.s(2), row.oi64(3), row.oi64(4));
            let full = settings.source(&skey).and_then(|s| super::full_path(s, &rel).ok());
            let tags = match full {
                Some(p) => tokio::task::spawn_blocking(move || read_tags(&p).unwrap_or_default()).await.unwrap_or_default(),
                None => vec![],
            };
            conn.exec(
                "INSERT INTO asset_embedded_tags (asset_id, tags, file_size, mtime_ns, version, updated_at) VALUES (%s, %s, %s, %s, %s, now()) \
                 ON CONFLICT (asset_id) DO UPDATE SET tags = excluded.tags, file_size = excluded.file_size, mtime_ns = excluded.mtime_ns, version = excluded.version, updated_at = now()",
                crate::args![aid, tags, fsize, mtime, VERSION],
            )
            .await?;
            done += 1;
        }
    }
    Ok(json!({"read": done}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xmp_and_clean() {
        let x = br#"junk<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:subject><rdf:Bag><rdf:li>#Beach</rdf:li><rdf:li>beach</rdf:li><rdf:li>Sun</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        assert_eq!(clean(xmp_tags(x)), vec!["Beach", "Sun"]);
    }
}
