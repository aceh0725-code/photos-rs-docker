//! 모션 포토·라이브 포토의 대표 사진 바꾸기 (앱 0.21.34, 앱 MotionKey.kt 와 같은 모양).
//! `convert?target=frame:<us>:<폭>` 은 영상의 한 장면 JPEG, `target=key:<us>` 는 그 장면을 대표 사진으로 삼은 새 모션 포토 JPEG
//! (구글 XMP + 삼성 꼬리표)를 돌려준다. 원본은 건드리지 않고, 새 사진으로 올리는 것은 화면이 기존 올리기 API 로 한다.
use bytes::Bytes;

use crate::config::Settings;
use crate::db::RowExt;
use crate::livemotion::{self, ConvertError};
use crate::stream;
use crate::web::ApiError;

type R<T> = Result<T, ConvertError>;

/// 삼성 꼬리표에서 영상 뒤에 오는 바이트 수: SEFH 머리(12) + 항목 2개(24) + 꼬리(8)
pub const SEF_TAIL: usize = 44;

/// 영상 `us` 장면 한 장을 JPEG 로 뽑는다. `width` 가 있으면 그 폭으로 줄이고(작은 미리보기), 없으면 영상 해상도 그대로 높은 화질
pub fn frame_jpeg(video: &[u8], us: i64, width: Option<u32>) -> R<Vec<u8>> {
    let d = livemotion::tmpdir()?;
    let (i, o) = (d.path().join("in.mp4"), d.path().join("f.jpg"));
    std::fs::write(&i, video).map_err(|e| ConvertError(e.to_string()))?;
    let mut a: Vec<String> = vec!["-ss".into(), format!("{:.3}", us.max(0) as f64 / 1e6), "-i".into(), i.to_string_lossy().into_owned(), "-frames:v".into(), "1".into()];
    if let Some(w) = width {
        a.extend(["-vf".into(), format!("scale={w}:-2")]);
    }
    a.extend(["-q:v".into(), if width.is_some() { "5".into() } else { "2".into() }, o.to_string_lossy().into_owned()]);
    livemotion::ffmpeg(&a, 60)?;
    let out = std::fs::read(&o).map_err(|e| ConvertError(e.to_string()))?;
    if out.len() < 4 {
        return Err(ConvertError("장면을 뽑지 못했어요".into()));
    }
    Ok(out)
}

/// JPEG 의 가로·세로 (SOFn)
pub fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 9 <= b.len() && b[i] == 0xFF {
        let m = b[i + 1];
        let len = ((b[i + 2] as usize) << 8) | b[i + 3] as usize;
        if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
            return Some((((b[i + 7] as u32) << 8) | b[i + 8] as u32, ((b[i + 5] as u32) << 8) | b[i + 6] as u32));
        }
        i += 2 + len;
    }
    None
}

/// 원본의 EXIF(TIFF) 에서 촬영 시각·카메라·노출·위치만 골라 새 TIFF 로 만든다 (Orientation=1, 가로·세로는 새 그림 크기). 읽을 수 없으면 None
pub fn key_exif(src_tiff: &[u8], w: u32, h: u32) -> Option<(Vec<u8>, Option<i64>)> {
    use exif::{Field, In, Tag, Value};
    let ex = exif::Reader::new().read_raw(src_tiff.to_vec()).ok()?;
    const KEEP: [Tag; 25] = [
        Tag::Make, Tag::Model, Tag::DateTime, Tag::DateTimeOriginal, Tag::DateTimeDigitized, Tag::SubSecTime, Tag::SubSecTimeOriginal,
        Tag::SubSecTimeDigitized, Tag::OffsetTime, Tag::OffsetTimeOriginal, Tag::OffsetTimeDigitized, Tag::ExposureTime, Tag::FNumber,
        Tag::PhotographicSensitivity, Tag::FocalLength, Tag::FocalLengthIn35mmFilm, Tag::WhiteBalance, Tag::Flash, Tag::LensModel,
        Tag::GPSLatitudeRef, Tag::GPSLatitude, Tag::GPSLongitudeRef, Tag::GPSLongitude, Tag::GPSAltitudeRef, Tag::GPSAltitude,
    ];
    const GPS_MORE: [Tag; 2] = [Tag::GPSTimeStamp, Tag::GPSDateStamp];
    let mut fields: Vec<Field> = ex
        .fields()
        .filter(|f| f.ifd_num == In::PRIMARY && (KEEP.contains(&f.tag) || GPS_MORE.contains(&f.tag)))
        .map(|f| Field { tag: f.tag, ifd_num: f.ifd_num, value: f.value.clone() })
        .collect();
    fields.push(Field { tag: Tag::Orientation, ifd_num: In::PRIMARY, value: Value::Short(vec![1]) });
    fields.push(Field { tag: Tag::PixelXDimension, ifd_num: In::PRIMARY, value: Value::Long(vec![w]) });
    fields.push(Field { tag: Tag::PixelYDimension, ifd_num: In::PRIMARY, value: Value::Long(vec![h]) });
    let mut wr = exif::experimental::Writer::new();
    for f in &fields {
        wr.push_field(f);
    }
    let mut cur = std::io::Cursor::new(Vec::new());
    wr.write(&mut cur, ex.little_endian()).ok()?;
    let ascii = |t: Tag| match ex.get_field(t, In::PRIMARY).map(|f| &f.value) {
        Some(Value::Ascii(v)) => v.first().map(|s| String::from_utf8_lossy(s).trim_matches(|c| c == '\0' || c == ' ').to_string()),
        _ => None,
    };
    let taken = ascii(Tag::DateTimeOriginal).or_else(|| ascii(Tag::DateTime)).and_then(|dt| {
        let off = ascii(Tag::OffsetTimeOriginal).or_else(|| ascii(Tag::OffsetTime)).unwrap_or_default();
        let naive = chrono::NaiveDateTime::parse_from_str(&dt, "%Y:%m:%d %H:%M:%S").ok()?;
        let secs = off.replace(':', "");
        let shift = if secs.len() == 5 && (secs.starts_with('+') || secs.starts_with('-')) {
            let sign = if secs.starts_with('-') { -1 } else { 1 };
            let (hh, mm): (i64, i64) = (secs[1..3].parse().ok()?, secs[3..5].parse().ok()?);
            sign * (hh * 3600 + mm * 60)
        } else {
            0
        };
        Some((naive.and_utc().timestamp() - shift) * 1000)
    });
    Some((cur.into_inner(), taken))
}

/// 구글 모션 포토 XMP (앱 MotionKey.xmp 와 같다)
pub fn xmp(video_len: usize, us: i64) -> Vec<u8> {
    let tail = SEF_TAIL;
    format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" xmlns:Container="http://ns.google.com/photos/1.0/container/" xmlns:Item="http://ns.google.com/photos/1.0/container/item/" GCamera:MotionPhoto="1" GCamera:MotionPhotoVersion="1" GCamera:MotionPhotoPresentationTimestampUs="{us}" GCamera:MicroVideo="1" GCamera:MicroVideoVersion="1" GCamera:MicroVideoOffset="{}" GCamera:MicroVideoPresentationTimestampUs="{us}"><Container:Directory><rdf:Seq><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0" Item:Padding="0"/></rdf:li><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{video_len}" Item:Padding="{tail}"/></rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#,
        video_len + tail
    )
    .into_bytes()
}

/// 삼성 꼬리표 (앱 MotionKey.samsung 과 같다): 기록 둘 + SEFH 목록 + 목록 크기 + "SEFT". 영상 뒤에는 SEF_TAIL(44) 바이트가 온다
pub fn samsung(mp4: &[u8], taken_ms: i64) -> Vec<u8> {
    let (utc_name, utc, vid_name) = (b"Image_UTC_Data".as_slice(), taken_ms.to_string().into_bytes(), b"MotionPhoto_Data".as_slice());
    let (lu, lv) = ((8 + utc_name.len() + utc.len()) as u32, (8 + vid_name.len() + mp4.len()) as u32);
    let mut o = Vec::with_capacity((lu + lv) as usize + SEF_TAIL);
    let rec = |o: &mut Vec<u8>, typ: u16, name: &[u8], val: &[u8]| {
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&typ.to_le_bytes());
        o.extend_from_slice(&(name.len() as u32).to_le_bytes());
        o.extend_from_slice(name);
        o.extend_from_slice(val);
    };
    rec(&mut o, 0x0A01, utc_name, &utc);
    rec(&mut o, 0x0A30, vid_name, mp4);
    o.extend_from_slice(b"SEFH");
    o.extend_from_slice(&107u32.to_le_bytes());
    o.extend_from_slice(&2u32.to_le_bytes());
    for (typ, back, len) in [(0x0A01u16, lu + lv, lu), (0x0A30u16, lv, lv)] {
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&typ.to_le_bytes());
        o.extend_from_slice(&back.to_le_bytes());
        o.extend_from_slice(&len.to_le_bytes());
    }
    o.extend_from_slice(&36u32.to_le_bytes());
    o.extend_from_slice(b"SEFT");
    o
}

fn app1(payload: &[u8]) -> R<Vec<u8>> {
    let len = payload.len() + 2;
    if len > 0xFFFF {
        return Err(ConvertError("APP1 이 너무 커요".into()));
    }
    let mut v = vec![0xFF, 0xE1, (len >> 8) as u8, len as u8];
    v.extend_from_slice(payload);
    Ok(v)
}

/// 뽑은 장면 JPEG 에 새 Exif·XMP 를 끼우고 뒤에 영상(삼성 꼬리표로 감싸서)을 붙인다
pub fn assemble(frame: &[u8], exif_tiff: Option<&[u8]>, mp4: &[u8], us: i64, taken_ms: i64) -> R<Vec<u8>> {
    if !livemotion::is_jpeg(frame) {
        return Err(ConvertError("JPEG 가 아니에요".into()));
    }
    // 장면 JPEG 의 맨 앞 APP0(JFIF)·APP1 은 건너뛰고 새 Exif·XMP 를 그 자리에 넣는다
    let mut i = 2;
    while i + 4 <= frame.len() && frame[i] == 0xFF && (frame[i + 1] == 0xE0 || frame[i + 1] == 0xE1) {
        i += 2 + (((frame[i + 2] as usize) << 8) | frame[i + 3] as usize);
    }
    let mut out = Vec::with_capacity(frame.len() + mp4.len() + 70_000);
    out.extend_from_slice(&frame[..2]);
    out.extend_from_slice(&[0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
    if let Some(t) = exif_tiff {
        out.extend_from_slice(&app1(&[b"Exif\0\0".as_slice(), t].concat())?);
    }
    out.extend_from_slice(&app1(&[b"http://ns.adobe.com/xap/1.0/\0".as_slice(), &xmp(mp4.len(), us)].concat())?);
    out.extend_from_slice(&frame[i..]);
    out.extend_from_slice(&samsung(mp4, taken_ms));
    Ok(out)
}

fn not_found_for(e: ConvertError) -> ApiError {
    stream::not_found(format!("live_convert:{}", crate::util::trunc_chars(&e.0, 80)))
}

/// 사진 원본에서 EXIF(TIFF) 바이트를 꺼낸다 (JPEG 의 APP1, HEIC 의 Exif 항목)
fn source_tiff(photo: &[u8]) -> Option<Vec<u8>> {
    if livemotion::is_jpeg(photo) {
        let seg = livemotion::jpeg_segment(photo, 0xE1, b"Exif\0\0")?;
        photo.get(seg.start + 10..seg.end).map(|s| s.to_vec())
    } else {
        livemotion::heic_exif_tiff(photo).ok()
    }
}

/// media_server::convert 의 "frame:…"·"key:…" 대상. (바이트, mime, 태그, 파일 이름)
pub fn convert(settings: &Settings, asset_id: &str, r: &tokio_postgres::Row, target: &str) -> Result<(Bytes, String, String, String), ApiError> {
    let parts: Vec<&str> = target.split(':').collect();
    let us: i64 = parts.get(1).and_then(|v| v.parse().ok()).filter(|v| *v >= 0 && *v < 4 * 3600 * 1_000_000).ok_or_else(|| stream::not_found("live_us"))?;
    let key = parts[0] == "key";
    let width: Option<u32> = if key { None } else { Some(parts.get(2).and_then(|v| v.parse().ok()).filter(|w| (32..=1920).contains(w)).unwrap_or(480)) };
    let embedded = r.os(8).as_deref() == Some("embedded_range");
    // 이 사진이 바뀔 수 있는지는 예전 변환과 같은 기준으로 본다 (임베디드는 iphone, 짝 영상은 galaxy)
    crate::media_server::plan(r, if embedded { "iphone" } else { "galaxy" })?;
    let (skey, rel, size, mtime, ino) = (r.s(1), r.s(2), r.oi64(3), r.oi64(4), r.oi64(5));
    let photo = crate::media_server::read_checked(settings, &skey, &rel, size, mtime, ino)?;
    let (video, mov): (Vec<u8>, Option<Vec<u8>>) = if embedded {
        let (off, len) = (r.oi64(9).unwrap_or(-1), r.oi64(10).unwrap_or(-1));
        let (o, l) = (off as usize, len as usize);
        if off < 0 || len <= 0 || o.checked_add(l).map_or(true, |e| e > photo.len()) {
            return Err(stream::not_found("live_range"));
        }
        (photo[o..o + l].to_vec(), None)
    } else {
        let (vkey, vrel) = (r.os(13).unwrap_or_default(), r.os(14).unwrap_or_default());
        let mov = crate::media_server::read_checked(settings, &vkey, &vrel, r.oi64(15), r.oi64(16), r.oi64(17))?;
        (mov.clone(), Some(mov))
    };
    let stem = {
        let n = crate::util::basename(&rel);
        n.rfind('.').filter(|i| *i > 0).map_or(n.to_string(), |i| n[..i].to_string())
    };
    let tag = format!("k|{asset_id}|{}|{}|{target}", size.unwrap_or(0), mtime.unwrap_or(0));
    if !key {
        let jpg = frame_jpeg(&video, us, width).map_err(not_found_for)?;
        return Ok((Bytes::from(jpg), "image/jpeg".into(), tag, format!("{stem}_frame.jpg")));
    }
    // 새 모션 포토: 영상은 그 파일의 mp4 그대로. 라이브 포토 짝(MOV)은 갤럭시용 변환 결과의 mp4 를 쓴다
    let mp4 = match mov {
        Some(m) => livemotion::samsungize_mp4(&livemotion::mov_to_mp4(&m, &livemotion::exif_info(&photo)).map_err(not_found_for)?, "SM-S948N").map_err(not_found_for)?,
        None => video.clone(),
    };
    let frame = frame_jpeg(&mp4, us, None).map_err(not_found_for)?;
    let (w, h) = jpeg_size(&frame).ok_or_else(|| stream::not_found("live_convert:size"))?;
    let (tiff, taken) = source_tiff(&photo).and_then(|t| key_exif(&t, w, h)).map(|(t, d)| (Some(t), d)).unwrap_or((None, None));
    let taken_ms = taken.unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let out = assemble(&frame, tiff.as_deref(), &mp4, us, taken_ms).map_err(not_found_for)?;
    Ok((Bytes::from(out), "image/jpeg".into(), tag, format!("{stem}_key.jpg")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samsung_tail_is_44_bytes_after_video_and_sizes_add_up() {
        let mp4 = vec![7u8; 1000];
        let t = samsung(&mp4, 1_700_000_000_123);
        let lu = 8 + 14 + 13;
        let lv = 8 + 16 + 1000;
        assert_eq!(t.len(), lu + lv + SEF_TAIL);
        assert!(t.ends_with(b"SEFT"));
        let sefh = t.len() - 44;
        assert_eq!(&t[sefh..sefh + 4], b"SEFH");
        let u32at = |o: usize| u32::from_le_bytes(t[o..o + 4].try_into().unwrap()) as usize;
        assert_eq!(u32at(sefh + 4), 107);
        assert_eq!(u32at(sefh + 8), 2);
        assert_eq!(u32at(sefh + 16), lu + lv); // 첫 항목: 거꾸로 = 두 기록 길이 합
        assert_eq!(u32at(sefh + 20), lu);
        assert_eq!(u32at(sefh + 28), lv);
        assert_eq!(u32at(sefh + 32), lv);
        assert_eq!(u32at(t.len() - 8), 36);
    }

    #[test]
    fn xmp_has_offsets() {
        let x = String::from_utf8(xmp(5000, 1_255_000)).unwrap();
        assert!(x.contains(r#"MotionPhotoPresentationTimestampUs="1255000""#));
        assert!(x.contains(r#"MicroVideoOffset="5044""#));
        assert!(x.contains(r#"Item:Length="5000" Item:Padding="44""#));
    }

    #[test]
    fn assemble_puts_xmp_after_exif_and_video_last() {
        let frame = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xDA, 0, 2, 9, 9, 0xFF, 0xD9].to_vec();
        let out = assemble(&frame, Some(b"II*\0\x08\0\0\0\0\0\0\0\0\0"), b"VIDEO", 1000, 5).unwrap();
        let s = String::from_utf8_lossy(&out).to_string();
        assert!(s.find("Exif").unwrap() < s.find("adobe.com/xap").unwrap());
        assert!(out.windows(5).any(|w| w == b"VIDEO"));
        assert!(out.ends_with(b"SEFT"));
        assert_eq!(jpeg_size(&[0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 20, 0, 30, 1, 1, 0x11, 0]), Some((30, 20)));
    }
}
