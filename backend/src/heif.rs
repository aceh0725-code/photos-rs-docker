//! HEIC/HEIF/AVIF 디코딩 (시스템 libheif 를 직접 부른다). 필요한 함수만 선언한다.
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Once;

#[repr(C)]
#[derive(Clone, Copy)]
struct HeifError {
    code: c_int,
    subcode: c_int,
    message: *const c_char,
}

#[repr(C)]
struct Ctx {
    _p: [u8; 0],
}
#[repr(C)]
struct Handle {
    _p: [u8; 0],
}
#[repr(C)]
struct Image {
    _p: [u8; 0],
}

const COLORSPACE_RGB: c_int = 1;
const CHROMA_RGB: c_int = 10;
const CHROMA_RGBA: c_int = 11;
const CHANNEL_INTERLEAVED: c_int = 10;

#[link(name = "heif")]
extern "C" {
    fn heif_init(params: *mut c_void) -> HeifError;
    fn heif_context_alloc() -> *mut Ctx;
    fn heif_context_free(ctx: *mut Ctx);
    fn heif_context_set_max_decoding_threads(ctx: *mut Ctx, n: c_int);
    fn heif_context_read_from_file(ctx: *mut Ctx, filename: *const c_char, opts: *const c_void) -> HeifError;
    fn heif_context_get_primary_image_handle(ctx: *mut Ctx, out: *mut *mut Handle) -> HeifError;
    fn heif_image_handle_release(h: *const Handle);
    fn heif_image_handle_get_width(h: *const Handle) -> c_int;
    fn heif_image_handle_get_height(h: *const Handle) -> c_int;
    fn heif_image_handle_has_alpha_channel(h: *const Handle) -> c_int;
    fn heif_image_handle_get_number_of_thumbnails(h: *const Handle) -> c_int;
    fn heif_image_handle_get_list_of_thumbnail_IDs(h: *const Handle, ids: *mut u32, count: c_int) -> c_int;
    fn heif_image_handle_get_thumbnail(h: *const Handle, id: u32, out: *mut *mut Handle) -> HeifError;
    fn heif_image_handle_get_color_profile_type(h: *const Handle) -> u32;
    fn heif_image_handle_get_raw_color_profile_size(h: *const Handle) -> usize;
    fn heif_image_handle_get_raw_color_profile(h: *const Handle, out: *mut c_void) -> HeifError;
    fn heif_decode_image(h: *const Handle, out: *mut *mut Image, cs: c_int, chroma: c_int, opts: *const c_void) -> HeifError;
    fn heif_image_get_width(img: *const Image, ch: c_int) -> c_int;
    fn heif_image_get_height(img: *const Image, ch: c_int) -> c_int;
    fn heif_image_get_plane_readonly(img: *const Image, ch: c_int, stride: *mut c_int) -> *const u8;
    fn heif_image_release(img: *const Image);
}

static INIT: Once = Once::new();

fn init() {
    INIT.call_once(|| unsafe {
        let _ = heif_init(std::ptr::null_mut()); // 플러그인(libde265, dav1d) 불러오기
    });
}

fn check(e: HeifError) -> Result<(), String> {
    if e.code == 0 {
        return Ok(());
    }
    let msg = if e.message.is_null() { String::new() } else { unsafe { CStr::from_ptr(e.message) }.to_string_lossy().into_owned() };
    Err(if msg.is_empty() { format!("heif_error_{}", e.code) } else { msg })
}

pub struct File {
    ctx: *mut Ctx,
    primary: *mut Handle,
}

unsafe impl Send for File {}

impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            if !self.primary.is_null() {
                heif_image_handle_release(self.primary);
            }
            heif_context_free(self.ctx);
        }
    }
}

/// 디코딩된 RGB(A) 8비트 이미지
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
    pub data: Vec<u8>,
}

fn decode_handle(h: *const Handle) -> Result<Decoded, String> {
    unsafe {
        let alpha = heif_image_handle_has_alpha_channel(h) != 0;
        let mut img: *mut Image = std::ptr::null_mut();
        check(heif_decode_image(h, &mut img, COLORSPACE_RGB, if alpha { CHROMA_RGBA } else { CHROMA_RGB }, std::ptr::null()))?;
        if img.is_null() {
            return Err("decode_failed".into());
        }
        let w = heif_image_get_width(img, CHANNEL_INTERLEAVED);
        let hh = heif_image_get_height(img, CHANNEL_INTERLEAVED);
        let mut stride: c_int = 0;
        let p = heif_image_get_plane_readonly(img, CHANNEL_INTERLEAVED, &mut stride);
        if p.is_null() || w <= 0 || hh <= 0 {
            heif_image_release(img);
            return Err("no_plane".into());
        }
        let bpp = if alpha { 4 } else { 3 };
        let row = w as usize * bpp;
        let mut data = Vec::with_capacity(row * hh as usize);
        for y in 0..hh as usize {
            let src = std::slice::from_raw_parts(p.add(y * stride as usize), row);
            data.extend_from_slice(src);
        }
        heif_image_release(img);
        Ok(Decoded { width: w as u32, height: hh as u32, alpha, data })
    }
}

impl File {
    pub fn open(path: &str) -> Result<File, String> {
        init();
        let c = CString::new(path).map_err(|_| "bad_path".to_string())?;
        unsafe {
            let ctx = heif_context_alloc();
            if ctx.is_null() {
                return Err("alloc".into());
            }
            heif_context_set_max_decoding_threads(ctx, 2);
            let mut f = File { ctx, primary: std::ptr::null_mut() };
            check(heif_context_read_from_file(ctx, c.as_ptr(), std::ptr::null()))?;
            let mut h: *mut Handle = std::ptr::null_mut();
            check(heif_context_get_primary_image_handle(ctx, &mut h))?;
            f.primary = h;
            Ok(f)
        }
    }

    /// 화면 기준 크기 (irot/imir 반영)
    pub fn size(&self) -> (u32, u32) {
        unsafe { (heif_image_handle_get_width(self.primary).max(0) as u32, heif_image_handle_get_height(self.primary).max(0) as u32) }
    }

    pub fn has_alpha(&self) -> bool {
        unsafe { heif_image_handle_has_alpha_channel(self.primary) != 0 }
    }

    /// ICC 프로파일 (nclx 만 있으면 None)
    pub fn icc(&self) -> Option<Vec<u8>> {
        unsafe {
            let t = heif_image_handle_get_color_profile_type(self.primary);
            let prof = u32::from_be_bytes(*b"prof");
            let ricc = u32::from_be_bytes(*b"rICC");
            if t != prof && t != ricc {
                return None;
            }
            let n = heif_image_handle_get_raw_color_profile_size(self.primary);
            if n == 0 {
                return None;
            }
            let mut buf = vec![0u8; n];
            check(heif_image_handle_get_raw_color_profile(self.primary, buf.as_mut_ptr() as *mut c_void)).ok()?;
            Some(buf)
        }
    }

    pub fn decode(&self) -> Result<Decoded, String> {
        decode_handle(self.primary)
    }

    /// 파일 안에 든 작은 썸네일 (없으면 None)
    pub fn thumbnail(&self) -> Option<Decoded> {
        unsafe {
            let n = heif_image_handle_get_number_of_thumbnails(self.primary);
            if n <= 0 {
                return None;
            }
            let mut ids = vec![0u32; n as usize];
            let got = heif_image_handle_get_list_of_thumbnail_IDs(self.primary, ids.as_mut_ptr(), n);
            if got <= 0 {
                return None;
            }
            let mut th: *mut Handle = std::ptr::null_mut();
            check(heif_image_handle_get_thumbnail(self.primary, ids[0], &mut th)).ok()?;
            if th.is_null() {
                return None;
            }
            let r = decode_handle(th).ok();
            heif_image_handle_release(th);
            r
        }
    }
}
