//! 이미지 디코딩·축소·인코딩 (예전 Pillow 코드). 썸네일·큰 이미지·흐린 미리보기를 만든다.
//!
//! - JPEG: mozjpeg (libjpeg-turbo) 로 읽는다. 결과보다 훨씬 크면 1/2·1/4·1/8 로 줄여서 디코딩한다 (Pillow draft 와 같다).
//! - HEIC/HEIF/AVIF: libheif (회전은 libheif 가 이미 반영한다).
//! - 그 밖(PNG/GIF/WebP/TIFF/BMP): image crate.
//! - 투명한 부분은 흰 배경으로 합성한다. ICC 프로파일은 RGB 원본일 때만 유지한다.
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};

use fast_image_resize as fr;

use crate::derivatives as dv;

#[derive(Debug)]
pub enum ImgError {
    /// 손상되었거나 지원하지 않는 파일. 다시 해도 소용없다.
    Media(String),
    /// 읽기 오류 (사라짐/권한/일시적 I/O)
    Io(std::io::Error),
}

impl std::fmt::Display for ImgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImgError::Media(s) => write!(f, "{s}"),
            ImgError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ImgError {}

fn media(s: &str) -> ImgError {
    ImgError::Media(s.to_string())
}

/// 8비트 RGB 이미지
#[derive(Clone)]
pub struct Rgb {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

pub type Icc = Option<Vec<u8>>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Jpeg,
    Heif,
    Other,
}

pub fn sniff(head: &[u8]) -> Format {
    if head.len() >= 3 && head[..3] == [0xFF, 0xD8, 0xFF] {
        return Format::Jpeg;
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        let brand = &head[8..12];
        let heif = [b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis", b"mif2"];
        if heif.iter().any(|b| &b[..] == brand) {
            return Format::Heif;
        }
        // 호환 브랜드 목록도 본다
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let end = size.min(head.len());
        let mut i = 16;
        while i + 4 <= end {
            if heif.iter().any(|b| &b[..] == &head[i..i + 4]) {
                return Format::Heif;
            }
            i += 4;
        }
    }
    Format::Other
}

fn read_head(path: &str) -> Result<Vec<u8>, ImgError> {
    let mut f = std::fs::File::open(path).map_err(ImgError::Io)?;
    let mut buf = vec![0u8; 64];
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) => return Err(ImgError::Io(e)),
        }
    }
    buf.truncate(n);
    Ok(buf)
}

// ---------- 방향 ----------

/// EXIF 방향(1~8)을 픽셀에 적용한다 (Pillow ImageOps.exif_transpose).
pub fn orient(img: Rgb, o: u32) -> Rgb {
    if !(2..=8).contains(&o) {
        return img;
    }
    let (w, h) = (img.w as usize, img.h as usize);
    let (dw, dh) = if o >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; dw * dh * 3];
    for y in 0..dh {
        for x in 0..dw {
            let (sx, sy) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let s = (sy * w + sx) * 3;
            let d = (y * dw + x) * 3;
            out[d..d + 3].copy_from_slice(&img.px[s..s + 3]);
        }
    }
    Rgb { w: dw as u32, h: dh as u32, px: out }
}

/// APP1 Exif 마커 내용에서 방향 값
fn exif_orientation(app1: &[u8]) -> Option<u32> {
    let tiff = app1.strip_prefix(b"Exif\0\0")?;
    let ex = exif::Reader::new().read_raw(tiff.to_vec()).ok()?;
    ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0)
}

// ---------- 디코딩 ----------

fn decode_jpeg(data: &[u8], max_pixels: i64, edge: u32) -> Result<Option<(Rgb, Icc)>, ImgError> {
    let r = catch_unwind(AssertUnwindSafe(|| -> Result<Option<(Rgb, Icc)>, ImgError> {
        let mut d = mozjpeg::Decompress::with_markers(&[mozjpeg::Marker::APP(1), mozjpeg::Marker::APP(2)])
            .from_mem(data)
            .map_err(|_| media("OSError"))?;
        let (w, h) = d.size();
        if w == 0 || h == 0 {
            return Err(media("OSError"));
        }
        if (w as i64) * (h as i64) > max_pixels {
            return Err(media("too_large"));
        }
        let mut orientation = None;
        let mut icc_parts: Vec<(u8, Vec<u8>)> = Vec::new();
        for m in d.markers() {
            if m.marker == mozjpeg::Marker::APP(1) && orientation.is_none() {
                orientation = exif_orientation(m.data);
            } else if m.marker == mozjpeg::Marker::APP(2) && m.data.len() > 14 && m.data.starts_with(b"ICC_PROFILE\0") {
                icc_parts.push((m.data[12], m.data[14..].to_vec()));
            }
        }
        icc_parts.sort_by_key(|p| p.0);
        let icc: Icc = if icc_parts.is_empty() { None } else { Some(icc_parts.into_iter().flat_map(|p| p.1).collect()) };
        let gray = matches!(d.color_space(), mozjpeg::ColorSpace::JCS_GRAYSCALE);
        let rgb_src = matches!(d.color_space(), mozjpeg::ColorSpace::JCS_YCbCr | mozjpeg::ColorSpace::JCS_RGB);
        if !gray && !rgb_src {
            return Ok(None); // CMYK 등: image crate 로 넘긴다
        }
        let longest = w.max(h) as u32;
        if edge > 0 && longest > edge * 2 {
            let ratio = edge as f64 / longest as f64;
            let rw = ((w as f64 * ratio).ceil() as usize).max(1);
            let rh = ((h as f64 * ratio).ceil() as usize).max(1);
            let scale = (w / rw).min(h / rh);
            let a = [8usize, 4, 2, 1].into_iter().find(|a| scale >= *a).unwrap_or(1);
            d.scale((8 / a) as u8);
        }
        let mut s = d.rgb().map_err(|_| media("OSError"))?;
        let (ow, oh) = (s.width(), s.height());
        let px: Vec<u8> = s.read_scanlines_flat().map_err(|_| media("OSError"))?;
        let _ = s.finish();
        if px.len() < ow * oh * 3 {
            return Err(media("OSError"));
        }
        let img = Rgb { w: ow as u32, h: oh as u32, px };
        let img = orient(img, orientation.unwrap_or(1));
        Ok(Some((img, if gray { None } else { icc })))
    }));
    match r {
        Ok(v) => v,
        Err(_) => Err(media("OSError")),
    }
}

fn from_dynamic(img: image::DynamicImage, icc: Icc) -> (Rgb, Icc) {
    use image::ColorType::*;
    let color = img.color();
    if color.has_alpha() {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let mut px = Vec::with_capacity((w * h * 3) as usize);
        for p in rgba.pixels() {
            let a = p[3] as u32;
            for c in 0..3 {
                px.push(((p[c] as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
            }
        }
        return (Rgb { w, h, px }, None);
    }
    let keep = matches!(color, Rgb8 | Rgb16 | Rgb32F);
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    (Rgb { w, h, px: rgb.into_raw() }, if keep { icc } else { None })
}

fn decode_other<R: std::io::BufRead + std::io::Seek>(reader: image::ImageReader<R>, max_pixels: i64) -> Result<(Rgb, Icc), ImgError> {
    use image::ImageDecoder;
    let reader = reader.with_guessed_format().map_err(ImgError::Io)?;
    if reader.format().is_none() {
        return Err(media("UnidentifiedImageError"));
    }
    let mut dec = reader.into_decoder().map_err(|e| map_image_err(e))?;
    let (w, h) = dec.dimensions();
    if (w as i64) * (h as i64) > max_pixels {
        return Err(media("too_large"));
    }
    let icc = dec.icc_profile().ok().flatten();
    let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).map_err(map_image_err)?;
    img.apply_orientation(orientation);
    Ok(from_dynamic(img, icc))
}

fn map_image_err(e: image::ImageError) -> ImgError {
    match e {
        image::ImageError::IoError(io) if io.raw_os_error().is_some() => ImgError::Io(io),
        image::ImageError::Unsupported(_) => media("UnidentifiedImageError"),
        image::ImageError::Limits(_) => media("DecompressionBombError"),
        _ => media("OSError"),
    }
}

fn decode_heif(path: &str, max_pixels: i64) -> Result<(Rgb, Icc), ImgError> {
    let f = crate::heif::File::open(path).map_err(|_| media("OSError"))?;
    let (w, h) = f.size();
    if (w as i64) * (h as i64) > max_pixels {
        return Err(media("too_large"));
    }
    let icc = f.icc();
    let d = f.decode().map_err(|_| media("OSError"))?;
    Ok(heif_to_rgb(d, icc))
}

fn heif_to_rgb(d: crate::heif::Decoded, icc: Icc) -> (Rgb, Icc) {
    if d.alpha {
        let mut px = Vec::with_capacity((d.width * d.height * 3) as usize);
        for p in d.data.chunks_exact(4) {
            let a = p[3] as u32;
            for c in 0..3 {
                px.push(((p[c] as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
            }
        }
        (Rgb { w: d.width, h: d.height, px }, None)
    } else {
        (Rgb { w: d.width, h: d.height, px: d.data }, icc)
    }
}

/// 디코딩 전에 어림한 메모리 (budget 에 빌릴 양). 파일 머리만 읽는다.
#[derive(Debug, Clone)]
pub struct MemPlan {
    pub fmt: &'static str,
    pub w: u32,
    pub h: u32,
    pub mb: u32,
}

/// open_image 가 실제로 하는 일을 따라 한 장을 풀 때 동시에 들고 있는 바이트를 어림한다.
/// - JPEG: 파일 전체(읽어 둠) + 줄여 디코딩한 RGB + 회전 사본. CMYK 등은 image crate 로 원래 크기로 푼다.
/// - HEIC/AVIF: 파일 + libheif 내부 YUV(1.5/px) + libheif RGB(A) + 그 복사본 + (알파면) 흰 배경 합성본.
/// - 그 밖(PNG·TIFF·WebP 등): 원래 색 형식 그대로 푼 것 + (알파면 RGBA 변환본) + RGB 결과 + (90도 회전이면 사본).
/// 머리를 못 읽으면 None (호출하는 쪽이 넉넉한 기본값을 쓴다).
pub fn plan_memory(path: &str, edge: u32) -> Option<MemPlan> {
    let head = read_head(path).ok()?;
    let file = std::fs::metadata(path).ok()?.len() as f64;
    let mb = |bytes: f64| ((bytes / 1_048_576.0).ceil() as u32).max(1);
    match sniff(&head) {
        Format::Jpeg => {
            let d = mozjpeg::Decompress::with_markers(&[]).from_path(path).ok()?;
            let (w, h) = d.size();
            let rgb = matches!(d.color_space(), mozjpeg::ColorSpace::JCS_YCbCr | mozjpeg::ColorSpace::JCS_RGB | mozjpeg::ColorSpace::JCS_GRAYSCALE);
            let px = (w * h) as f64;
            let bytes = if rgb {
                let longest = w.max(h) as u32;
                let mut a = 1.0;
                if edge > 0 && longest > edge * 2 {
                    let ratio = edge as f64 / longest as f64;
                    let rw = ((w as f64 * ratio).ceil() as usize).max(1);
                    let rh = ((h as f64 * ratio).ceil() as usize).max(1);
                    let scale = (w / rw).min(h / rh);
                    a = [8usize, 4, 2, 1].into_iter().find(|x| scale >= *x).unwrap_or(1) as f64;
                }
                file + px / (a * a) * 3.0 * 2.0
            } else {
                file + px * (4.0 + 3.0) // CMYK 원래 크기 + RGB
            };
            Some(MemPlan { fmt: if rgb { "jpeg" } else { "jpeg-cmyk" }, w: w as u32, h: h as u32, mb: mb(bytes) })
        }
        Format::Heif => {
            let f = crate::heif::File::open(path).ok()?;
            let (w, h) = f.size();
            let alpha = f.has_alpha();
            let px = w as f64 * h as f64;
            let bpp = if alpha { 4.0 } else { 3.0 };
            let bytes = file + px * (1.5 + bpp * 2.0 + if alpha { 3.0 } else { 0.0 });
            Some(MemPlan { fmt: if alpha { "heif-alpha" } else { "heif" }, w, h, mb: mb(bytes) })
        }
        Format::Other => {
            use image::ImageDecoder;
            let r = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
            let fmt = match r.format() {
                Some(image::ImageFormat::Png) => "png",
                Some(image::ImageFormat::Tiff) => "tiff",
                Some(image::ImageFormat::WebP) => "webp",
                Some(image::ImageFormat::Gif) => "gif",
                Some(image::ImageFormat::Bmp) => "bmp",
                _ => "other",
            };
            let mut dec = r.into_decoder().ok()?;
            let (w, h) = dec.dimensions();
            let ct = dec.color_type();
            let rot = matches!(
                dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms),
                image::metadata::Orientation::Rotate90
                    | image::metadata::Orientation::Rotate270
                    | image::metadata::Orientation::Rotate90FlipH
                    | image::metadata::Orientation::Rotate270FlipH
            );
            let b = ct.bytes_per_pixel() as f64;
            let px = w as f64 * h as f64;
            let bytes = px * (b + if ct.has_alpha() { 4.0 } else { 0.0 } + 3.0 + if rot { b } else { 0.0 });
            Some(MemPlan { fmt, w, h, mb: mb(bytes) })
        }
    }
}

/// 원본 파일을 연다. edge: 만들 가장 긴 변 (JPEG 은 이보다 2배 넘게 크면 줄여서 디코딩).
pub fn open_image(path: &str, max_pixels: i64, edge: u32) -> Result<(Rgb, Icc), ImgError> {
    let head = read_head(path)?;
    match sniff(&head) {
        Format::Jpeg => {
            let data = std::fs::read(path).map_err(ImgError::Io)?;
            if let Some(r) = decode_jpeg(&data, max_pixels, edge)? {
                return Ok(r);
            }
            decode_other(image::ImageReader::new(std::io::Cursor::new(&data[..])), max_pixels)
        }
        Format::Heif => decode_heif(path, max_pixels),
        Format::Other => {
            let f = std::fs::File::open(path).map_err(ImgError::Io)?;
            decode_other(image::ImageReader::new(std::io::BufReader::new(f)), max_pixels)
        }
    }
}

/// 메모리의 JPEG/WebP 등 (ffmpeg 프레임, 이미 만든 썸네일 파일)
pub fn decode_mem(data: &[u8]) -> Result<(Rgb, Icc), ImgError> {
    if sniff(data) == Format::Jpeg {
        if let Some(r) = decode_jpeg(data, i64::MAX, 0)? {
            return Ok(r);
        }
    }
    decode_other(image::ImageReader::new(std::io::Cursor::new(data)), i64::MAX)
}

pub fn decode_file(path: &str) -> Result<(Rgb, Icc), ImgError> {
    let data = std::fs::read(path).map_err(ImgError::Io)?;
    decode_mem(&data)
}

/// 흐린 미리보기용으로 원본을 아주 빠르게 읽는다: JPEG 은 1/8 축소 디코딩, HEIC 는 파일 안의 썸네일. 못 하면 None.
pub fn fast_source(path: &str) -> Option<Rgb> {
    let lower = path.to_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        let data = std::fs::read(path).ok()?;
        // Pillow draft("RGB", (128,128)) 와 같은 축소 배율
        return decode_jpeg(&data, i64::MAX, 64).ok().flatten().map(|r| r.0);
    }
    if lower.ends_with(".heic") || lower.ends_with(".heif") {
        let f = crate::heif::File::open(path).ok()?;
        let t = f.thumbnail()?;
        return Some(heif_to_rgb(t, None).0);
    }
    None
}

// ---------- 축소 ----------

pub fn resize(img: &Rgb, nw: u32, nh: u32, alg: fr::ResizeAlg) -> Rgb {
    if nw == img.w && nh == img.h {
        return img.clone();
    }
    let src = fr::images::ImageRef::new(img.w, img.h, &img.px, fr::PixelType::U8x3).expect("buffer size");
    let mut dst = fr::images::Image::new(nw, nh, fr::PixelType::U8x3);
    let mut r = fr::Resizer::new();
    r.resize(&src, &mut dst, &fr::ResizeOptions::new().resize_alg(alg)).expect("resize");
    Rgb { w: nw, h: nh, px: dst.into_vec() }
}

fn py_round(v: f64) -> u32 {
    v.round_ties_even().max(0.0) as u32
}

// ---------- 인코딩 ----------

pub fn encode_jpeg(img: &Rgb, quality: u8, subsampling: u8, big: bool, icc: Option<&[u8]>) -> Vec<u8> {
    let r = catch_unwind(AssertUnwindSafe(|| -> std::io::Result<Vec<u8>> {
        let mut c = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
        c.set_fastest_defaults();
        c.set_size(img.w as usize, img.h as usize);
        c.set_quality(quality as f32);
        let s = match subsampling {
            0 => (1, 1),
            1 => (2, 1),
            _ => (2, 2),
        };
        c.set_chroma_sampling_pixel_sizes(s, s);
        if big {
            c.set_progressive_mode();
        }
        c.set_optimize_coding(big);
        let mut st = c.start_compress(Vec::with_capacity(img.px.len() / 8))?;
        if let Some(icc) = icc {
            if !icc.is_empty() {
                st.write_icc_profile(icc);
            }
        }
        st.write_scanlines(&img.px)?;
        st.finish()
    }));
    match r {
        Ok(Ok(v)) => v,
        _ => Vec::new(),
    }
}

pub fn encode_webp(img: &Rgb, quality: f32, icc: Option<&[u8]>) -> Vec<u8> {
    let enc = webp::Encoder::from_rgb(&img.px, img.w, img.h);
    let mut cfg = match webp::WebPConfig::new() {
        Ok(c) => c,
        Err(_) => return enc.encode(quality).to_vec(),
    };
    cfg.quality = quality;
    cfg.method = 2;
    let data: Vec<u8> = match enc.encode_advanced(&cfg) {
        Ok(m) => m.to_vec(),
        Err(_) => enc.encode(quality).to_vec(),
    };
    match icc {
        Some(icc) if !icc.is_empty() => add_webp_icc(&data, img.w, img.h, icc),
        _ => data,
    }
}

/// 단순 WebP(VP8) 앞에 VP8X + ICCP 청크를 넣는다 (Pillow 가 icc_profile 로 저장한 모양)
fn add_webp_icc(data: &[u8], w: u32, h: u32, icc: &[u8]) -> Vec<u8> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" || data.get(12..16) == Some(b"VP8X") {
        return data.to_vec();
    }
    let chunks = &data[12..];
    let mut body = Vec::with_capacity(chunks.len() + icc.len() + 40);
    body.extend_from_slice(b"WEBP");
    body.extend_from_slice(b"VP8X");
    body.extend_from_slice(&10u32.to_le_bytes());
    body.push(0x20); // ICC 있음
    body.extend_from_slice(&[0, 0, 0]);
    body.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
    body.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
    body.extend_from_slice(b"ICCP");
    body.extend_from_slice(&(icc.len() as u32).to_le_bytes());
    body.extend_from_slice(icc);
    if icc.len() % 2 == 1 {
        body.push(0);
    }
    body.extend_from_slice(chunks);
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// 규격 하나를 만든다 (긴 변을 spec.size 로 줄이고 JPEG/WebP 로 저장)
pub fn render(img: &Rgb, icc: Option<&[u8]>, spec: &dv::Spec) -> Vec<u8> {
    let (w, h) = (img.w as f64, img.h as f64);
    let scale = (spec.size as f64 / w).min(spec.size as f64 / h);
    let resized;
    let out = if scale < 1.0 {
        let nw = py_round(w * scale).max(1);
        let nh = py_round(h * scale).max(1);
        resized = resize(img, nw, nh, fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3));
        &resized
    } else {
        img
    };
    let big = spec.size > 480;
    if dv::is_webp(spec) {
        return encode_webp(out, dv::WEBP_QUALITY as f32, icc);
    }
    let (q, sub) = dv::encode_params(spec);
    encode_jpeg(out, q as u8, sub as u8, big, icc)
}

// ---------- 흐린 미리보기 ----------

pub const PH_EDGE: u32 = 32;
const GLASS_BLUR: f64 = 3.2;
const GLASS_VEIL: f64 = 0.22;

/// Pillow Image.thumbnail 의 크기 계산 (비율 유지, 상자 안)
fn thumb_size(w: u32, h: u32, bx: u32, by: u32) -> (u32, u32) {
    if bx >= w && by >= h {
        return (w, h);
    }
    let aspect = w as f64 / h as f64;
    let (x, y) = (bx as f64, by as f64);
    let round_aspect = |n: f64, key: &dyn Fn(f64) -> f64| -> u32 {
        let (a, b) = (n.floor(), n.ceil());
        let pick = if key(b) < key(a) { b } else { a };
        (pick as i64).max(1) as u32
    };
    if x / y >= aspect {
        let nx = round_aspect(y * aspect, &|n| (aspect - n / y).abs());
        (nx, by)
    } else {
        let ny = round_aspect(x / aspect, &|n| if n == 0.0 { 0.0 } else { (aspect - x / n).abs() });
        (bx, ny)
    }
}

fn gaussian_kernel(sigma: f64) -> Vec<f64> {
    let r = (sigma * 3.0).ceil() as i32;
    let mut k: Vec<f64> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp()).collect();
    let s: f64 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= s);
    k
}

fn blur(px: &[f64], w: usize, h: usize, sigma: f64) -> Vec<f64> {
    let k = gaussian_kernel(sigma);
    let r = (k.len() / 2) as i64;
    let mut tmp = vec![0.0; px.len()];
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let mut acc = 0.0;
                for (i, kv) in k.iter().enumerate() {
                    let sx = (x as i64 + i as i64 - r).clamp(0, w as i64 - 1) as usize;
                    acc += px[(y * w + sx) * 3 + c] * kv;
                }
                tmp[(y * w + x) * 3 + c] = acc;
            }
        }
    }
    let mut out = vec![0.0; px.len()];
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let mut acc = 0.0;
                for (i, kv) in k.iter().enumerate() {
                    let sy = (y as i64 + i as i64 - r).clamp(0, h as i64 - 1) as usize;
                    acc += tmp[(sy * w + x) * 3 + c] * kv;
                }
                out[(y * w + x) * 3 + c] = acc;
            }
        }
    }
    out
}

/// 32px '불투명 유리' 미리보기 JPEG (수백 바이트)
pub fn placeholder(img: &Rgb) -> Vec<u8> {
    let (tw, th) = thumb_size(img.w, img.h, PH_EDGE, PH_EDGE);
    let small = resize(img, tw, th, fr::ResizeAlg::Convolution(fr::FilterType::Bilinear));
    let (w, h) = (small.w as i64, small.h as i64);
    let pad = (GLASS_BLUR * 3.0) as i64;
    let (bw, bh) = ((w + 2 * pad) as usize, (h + 2 * pad) as usize);
    // 가장자리를 반사해 늘린다 (3x3 타일, 밖은 검정)
    let mut big = vec![0.0f64; bw * bh * 3];
    for by in 0..bh as i64 {
        for bx in 0..bw as i64 {
            let (x, y) = (bx - pad, by - pad);
            let tx = x.div_euclid(w);
            let ty = y.div_euclid(h);
            if !(-1..=1).contains(&tx) || !(-1..=1).contains(&ty) {
                continue;
            }
            let mut sx = x.rem_euclid(w);
            let mut sy = y.rem_euclid(h);
            if tx != 0 {
                sx = w - 1 - sx;
            }
            if ty != 0 {
                sy = h - 1 - sy;
            }
            let s = ((sy * w + sx) * 3) as usize;
            let d = (by as usize * bw + bx as usize) * 3;
            for c in 0..3 {
                big[d + c] = small.px[s + c] as f64;
            }
        }
    }
    let blurred = blur(&big, bw, bh, GLASS_BLUR);
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let s = (((y + pad) as usize) * bw + (x + pad) as usize) * 3;
            let (r, g, b) = (blurred[s].round().clamp(0.0, 255.0), blurred[s + 1].round().clamp(0.0, 255.0), blurred[s + 2].round().clamp(0.0, 255.0));
            // ImageEnhance.Color(1.25): 회색(L)과의 차이를 키운다
            let l = ((r * 299.0 + g * 587.0 + b * 114.0) / 1000.0).round();
            for v in [r, g, b] {
                let e = (l + (v - l) * 1.25).round().clamp(0.0, 255.0);
                // 흰 막을 섞는다
                let o = e * (1.0 - GLASS_VEIL) + 255.0 * GLASS_VEIL;
                px.push(o.round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    let glass = Rgb { w: w as u32, h: h as u32, px };
    encode_placeholder(&glass)
}

fn encode_placeholder(img: &Rgb) -> Vec<u8> {
    let r = catch_unwind(AssertUnwindSafe(|| -> std::io::Result<Vec<u8>> {
        let mut c = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
        c.set_fastest_defaults();
        c.set_size(img.w as usize, img.h as usize);
        c.set_quality(55.0);
        c.set_chroma_sampling_pixel_sizes((2, 2), (2, 2));
        c.set_optimize_coding(true);
        let mut st = c.start_compress(Vec::new())?;
        st.write_scanlines(&img.px)?;
        st.finish()
    }));
    r.ok().and_then(|v| v.ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> Rgb {
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, 128]);
            }
        }
        Rgb { w, h, px }
    }

    #[test]
    fn thumb_sizes() {
        assert_eq!(thumb_size(4000, 3000, 32, 32), (32, 24));
        assert_eq!(thumb_size(3000, 4000, 32, 32), (24, 32));
        assert_eq!(thumb_size(20, 10, 32, 32), (20, 10));
        assert_eq!(thumb_size(1000, 10, 32, 32), (32, 1));
    }

    #[test]
    fn encode_roundtrip() {
        let img = gradient(400, 300);
        let spec = dv::Spec { type_: "thumb", size: 160 };
        let jpg = render(&img, None, &spec);
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
        let (back, _) = decode_mem(&jpg).unwrap();
        assert_eq!((back.w, back.h), (160, 120));
        let ph = placeholder(&img);
        assert!(ph.len() > 100 && ph.len() < 2000, "{}", ph.len());
        let (p, _) = decode_mem(&ph).unwrap();
        assert_eq!((p.w, p.h), (32, 24));
        let web = encode_webp(&img, 80.0, Some(b"fakeicc"));
        assert_eq!(&web[12..16], b"VP8X");
        let (wb, _) = decode_mem(&web).unwrap();
        assert_eq!((wb.w, wb.h), (400, 300));
    }

    #[test]
    fn orientation() {
        let img = gradient(4, 2);
        let r = orient(img.clone(), 6);
        assert_eq!((r.w, r.h), (2, 4));
        // 90도 시계 방향: 새 (0,0) 은 원본 왼쪽 아래
        assert_eq!(&r.px[0..3], &img.px[(1 * 4) * 3..(1 * 4) * 3 + 3]);
    }

    /// 성능 측정: BENCH_FILE=<사진> cargo test --release bench_pipeline -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_pipeline() {
        use std::time::Instant;
        let path = std::env::var("BENCH_FILE").expect("BENCH_FILE");
        let n: u32 = std::env::var("BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        let thumbs: Vec<dv::Spec> = dv::IMAGE_SPECS.iter().filter(|s| s.type_ == "thumb").copied().collect();
        let large: Vec<dv::Spec> = dv::IMAGE_SPECS.iter().filter(|s| s.type_ != "thumb").copied().collect();
        let t = Instant::now();
        for _ in 0..n { let _ = open_image(&path, 200_000_000, 480).unwrap(); }
        println!("decode@480  {:8.1} ms", ms(t));
        let (img, icc) = open_image(&path, 200_000_000, 480).unwrap();
        println!("  decoded size {}x{}", img.w, img.h);
        for sp in &thumbs {
            let t = Instant::now();
            let mut b = 0;
            for _ in 0..n { b = render(&img, icc.as_deref(), sp).len(); }
            println!("render {:>5} {:8.1} ms  {} bytes", sp.size, ms(t), b);
        }
        let t = Instant::now();
        for _ in 0..n { let _ = crate::worker::placeholder::make(&img); }
        println!("placeholder {:8.1} ms", ms(t));
        let t = Instant::now();
        for _ in 0..n { let _ = open_image(&path, 200_000_000, 1600).unwrap(); }
        println!("decode@1600 {:8.1} ms", ms(t));
        let (img, icc) = open_image(&path, 200_000_000, 1600).unwrap();
        for sp in &large {
            let t = Instant::now();
            let mut b = 0;
            for _ in 0..n { b = render(&img, icc.as_deref(), sp).len(); }
            println!("render {:>5} {:8.1} ms  {} bytes", sp.size, ms(t), b);
        }
    }
}
