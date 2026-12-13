//! iOS backend boundary for iomfb-rs. This crate does not vendor that library.
//! Physical display ownership is not implied by a successful compile.

use fb_contract::{Capabilities, PixelFormat, Profile, Reject};

/// Pinned independent dependency. Update only when the pin changes on purpose.
pub const IOMFB_RS_REPOSITORY: &str = "https://github.com/Wawona/iomfb-rs";
pub const IOMFB_RS_COMMIT: &str = "7d952c5bfd2ee791a5abc6a9be40f8d6951fa339";

/// Byte offset of a BGRA pixel. `None` when the write would pass `alloc`.
pub fn checked_px_offset(bpr: usize, x: usize, y: usize, alloc: usize) -> Option<usize> {
    let row = y.checked_mul(bpr)?;
    let col = x.checked_mul(4)?;
    let off = row.checked_add(col)?;
    let end = off.checked_add(4)?;
    if end > alloc { None } else { Some(off) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeProbe {
    pub linked: bool,
    pub can_present: bool,
    pub detail: &'static str,
}

/// Negative fixture. Host and non-iOS builds use this. It is not the device path.
pub fn probe_unlinked() -> NativeProbe {
    NativeProbe {
        linked: false,
        can_present: false,
        detail: "iomfb-rs is not linked; present capability is absent",
    }
}

/// Device path. Allocates an IOSurface through iomfb-rs and does not open a display.
#[cfg(target_os = "ios")]
pub fn probe_linked() -> NativeProbe {
    let report = paint_iosurface();
    NativeProbe {
        linked: !report.starts_with("create_failed"),
        can_present: false,
        detail: if report.starts_with("create_failed") {
            "iomfb-rs IOSurfaceCreate failed"
        } else {
            "iomfb-rs IOSurface painted; display present was not called"
        },
    }
}

#[cfg(target_os = "ios")]
fn put_px(base: *mut u8, bpr: usize, alloc: usize, x: usize, y: usize, px: [u8; 4]) -> bool {
    let Some(off) = checked_px_offset(bpr, x, y, alloc) else {
        return false;
    };
    unsafe {
        let p = base.add(off);
        std::ptr::copy_nonoverlapping(px.as_ptr(), p, 4);
    }
    true
}

#[cfg(target_os = "ios")]
fn get_px(base: *const u8, bpr: usize, alloc: usize, x: usize, y: usize) -> [u8; 4] {
    let Some(off) = checked_px_offset(bpr, x, y, alloc) else {
        return [0, 0, 0, 0];
    };
    let mut px = [0u8; 4];
    unsafe {
        std::ptr::copy_nonoverlapping(base.add(off), px.as_mut_ptr(), 4);
    }
    px
}

/// CPU paint of a non-square IOSurface. No display submit. The surface is released
/// before the string returns.
#[cfg(target_os = "ios")]
pub fn paint_iosurface() -> String {
    const W: u32 = 7;
    const H: u32 = 5;
    let Some(surface) = iomfb::IoSurface::create(W, H, iomfb::PixelFormat::Bgra8888) else {
        return "create_failed".into();
    };
    let width = surface.width();
    let height = surface.height();
    let bpr = surface.bytes_per_row() as usize;
    let id = surface.id();
    let fourcc = surface.fourcc();
    let raw = surface.as_ptr();
    let alloc = unsafe { iosurface_alloc_size(raw) };
    let locked = unsafe { iosurface_lock(raw) };
    if locked != 0 {
        return format!("lock_failed {locked}");
    }
    let base = unsafe { iosurface_base(raw) };
    if base.is_null() || width < 5 || height < 4 || bpr < width as usize * 4 {
        unsafe { iosurface_unlock(raw) };
        return "bad_geometry".into();
    }
    let tl = [0u8, 0, 255, 255];
    let tr = [0u8, 255, 0, 255];
    let bl = [255u8, 0, 0, 255];
    let br = [0u8, 255, 255, 255];
    let marker = [153u8, 102, 51, 255];
    let alpha = [76u8, 51, 26, 128];
    let w = width as usize;
    let h = height as usize;
    if !put_px(base, bpr, alloc, 0, 0, tl)
        || !put_px(base, bpr, alloc, w - 1, 0, tr)
        || !put_px(base, bpr, alloc, 0, h - 1, bl)
        || !put_px(base, bpr, alloc, w - 1, h - 1, br)
        || !put_px(base, bpr, alloc, 2, h - 2, marker)
        || !put_px(base, bpr, alloc, 3, 1, alpha)
    {
        unsafe { iosurface_unlock(raw) };
        return "write_past_alloc".into();
    }
    // Horizontal bar on row 2 and a vertical bar on column 1. Frame 3 is the
    // blue byte of pixel (4, 2). These are pixels, not a text label.
    for x in 1..w - 1 {
        if get_px(base, bpr, alloc, x, 2) == [0, 0, 0, 0]
            && !put_px(base, bpr, alloc, x, 2, [0, 0, 32, 255])
        {
            unsafe { iosurface_unlock(raw) };
            return "write_past_alloc".into();
        }
    }
    for y in 1..h - 1 {
        if get_px(base, bpr, alloc, 1, y) == [0, 0, 0, 0]
            && !put_px(base, bpr, alloc, 1, y, [0, 32, 0, 255])
        {
            unsafe { iosurface_unlock(raw) };
            return "write_past_alloc".into();
        }
    }
    if !put_px(base, bpr, alloc, 4, 2, [5, 0, 0, 255]) {
        unsafe { iosurface_unlock(raw) };
        return "write_past_alloc".into();
    }
    let got_tl = get_px(base, bpr, alloc, 0, 0);
    let got_tr = get_px(base, bpr, alloc, w - 1, 0);
    let got_bl = get_px(base, bpr, alloc, 0, h - 1);
    let got_br = get_px(base, bpr, alloc, w - 1, h - 1);
    let got_mk = get_px(base, bpr, alloc, 2, h - 2);
    let got_al = get_px(base, bpr, alloc, 3, 1);
    let got_frame = get_px(base, bpr, alloc, 4, 2);
    if got_tl != tl || got_tr != tr || got_bl != bl || got_br != br || got_mk != marker || got_al != alpha
        || got_frame != [5, 0, 0, 255]
    {
        unsafe { iosurface_unlock(raw) };
        return "pixel_mismatch".into();
    }
    let Some(span) = bpr.checked_mul(h) else {
        unsafe { iosurface_unlock(raw) };
        return "alloc_overflow".into();
    };
    if alloc < span {
        unsafe { iosurface_unlock(raw) };
        return format!("alloc_short {alloc}");
    }
    let mut packed = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let px = get_px(base, bpr, alloc, x, y);
            let i = (y * w + x) * 4;
            packed[i..i + 4].copy_from_slice(&px);
        }
    }
    if let Ok(mut slot) = last_packed().lock() {
        *slot = packed;
    }
    let unlocked = unsafe { iosurface_unlock(raw) };
    drop(surface);
    let text = format!(
        "cpu_fill w={width} h={height} bpr={bpr} alloc={alloc} id={id} fourcc={fourcc:08x} frame_b=5 unlock={unlocked} metal=not_called present=not_called"
    );
    if let Ok(mut slot) = last_meta().lock() {
        *slot = text.clone();
    }
    text
}

#[cfg(target_os = "ios")]
fn metal_limit() -> String {
    let Some(dev) = iomfb::MetalDevice::system() else {
        return "metal_device=null gpu_pattern=not_run".into();
    };
    match dev.new_queue() {
        None => "metal_queue=null gpu_pattern=not_run".into(),
        Some(_) => "metal_device=ok gpu_pattern=not_run clear_is_not_the_pattern".into(),
    }
}

#[cfg(target_os = "ios")]
#[allow(dead_code)]
fn userspace_present(surface: *mut core::ffi::c_void) -> String {
    iomfb::set_channel(Some(iomfb::Channel::TrollStore));
    if iomfb::configure_userland(7, 5).is_err() {
        return "userspace_present=configure_failed".into();
    }
    match iomfb::Display::main() {
        Err(err) => format!("userspace_present=open_err:{err:?}"),
        Ok(display) => match display.present_iosurface(surface) {
            Ok(status) => format!(
                "path=userland_bookkeeping callback=unset token:{} wait:{:?} hardware=not_called",
                status.token, status.wait
            ),
            Err(err) => format!("userspace_present=err:{err:?}"),
        },
    }
}

#[cfg(target_os = "ios")]
fn last_meta() -> &'static std::sync::Mutex<String> {
    static LAST_META: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
    LAST_META.get_or_init(|| std::sync::Mutex::new(String::new()))
}

fn last_packed() -> &'static std::sync::Mutex<Vec<u8>> {
    static LAST_PACKED: std::sync::OnceLock<std::sync::Mutex<Vec<u8>>> = std::sync::OnceLock::new();
    LAST_PACKED.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

#[cfg(target_os = "ios")]
unsafe fn iosurface_lock(raw: *mut core::ffi::c_void) -> i32 {
    unsafe extern "C" {
        fn IOSurfaceLock(buffer: *mut core::ffi::c_void, options: u32, seed: *mut u32) -> i32;
    }
    unsafe { IOSurfaceLock(raw, 0, core::ptr::null_mut()) }
}

#[cfg(target_os = "ios")]
unsafe fn iosurface_unlock(raw: *mut core::ffi::c_void) -> i32 {
    unsafe extern "C" {
        fn IOSurfaceUnlock(buffer: *mut core::ffi::c_void, options: u32, seed: *mut u32) -> i32;
    }
    unsafe { IOSurfaceUnlock(raw, 0, core::ptr::null_mut()) }
}

#[cfg(target_os = "ios")]
unsafe fn iosurface_alloc_size(raw: *mut core::ffi::c_void) -> usize {
    unsafe extern "C" {
        fn IOSurfaceGetAllocSize(buffer: *mut core::ffi::c_void) -> usize;
    }
    unsafe { IOSurfaceGetAllocSize(raw) }
}

#[cfg(target_os = "ios")]
unsafe fn iosurface_base(raw: *mut core::ffi::c_void) -> *mut u8 {
    unsafe extern "C" {
        fn IOSurfaceGetBaseAddress(buffer: *mut core::ffi::c_void) -> *mut u8;
    }
    unsafe { IOSurfaceGetBaseAddress(raw) }
}

/// Tightly packed BGRA copy of the last paint. Stride padding is not included.
/// Drawing this in UIKit is not an IOMFB present.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn fb_ios_pixels(out: *mut u8, cap: usize, width: *mut u32, height: *mut u32) -> i32 {
    if out.is_null() || width.is_null() || height.is_null() {
        return -1;
    }
    let _ = paint_iosurface();
    let guard = match last_packed().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    if guard.len() < 7 * 5 * 4 || guard.len() > cap {
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(guard.as_ptr(), out, guard.len());
        *width = 7;
        *height = 5;
    }
    0
}

/// No IOSurface, Metal, or display call.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn fb_ios_ping(buf: *mut i8, cap: usize) -> i32 {
    write_c_str(buf, cap, "ping=ok")
}

/// Metal device query only. Does not draw and does not present.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn fb_ios_metal(buf: *mut i8, cap: usize) -> i32 {
    write_c_str(buf, cap, &metal_limit())
}

#[cfg(target_os = "ios")]
fn write_c_str(buf: *mut i8, cap: usize, text: &str) -> i32 {
    if buf.is_null() || cap < 8 {
        return -1;
    }
    let bytes = text.as_bytes();
    let n = bytes.len().min(cap - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast(), n);
        *buf.add(n) = 0;
    }
    0
}

/// C string for the lab tipa. Does not present to the panel.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn fb_ios_probe_json(buf: *mut i8, cap: usize) -> i32 {
    if buf.is_null() || cap < 8 {
        return -1;
    }
    let text = last_meta().lock().map(|g| g.clone()).unwrap_or_default();
    if text.is_empty() {
        return write_c_str(buf, cap, "no_capture");
    }
    let bytes = text.as_bytes();
    let n = bytes.len().min(cap - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast(), n);
        *buf.add(n) = 0;
    }
    if text.starts_with("create_failed") { 1 } else { 0 }
}

pub fn capabilities_from_probe(probe: &NativeProbe, trollstore: bool) -> Result<Capabilities, Reject> {
    if !probe.can_present {
        return Err(Reject::CapabilityMissing);
    }
    Ok(Capabilities {
        profile: if trollstore {
            Profile::ModeBIosTrollStore
        } else {
            Profile::ModeBIosJailbreak
        },
        os_build_accepted: true,
        can_enumerate: true,
        can_present: true,
        can_rotate: false,
        pixel_format: PixelFormat::Bgra8,
        width: 0,
        height: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_is_full_commit() {
        assert_eq!(IOMFB_RS_COMMIT.len(), 40);
        assert!(IOMFB_RS_REPOSITORY.contains("iomfb-rs"));
    }

    #[test]
    fn stride_offset_rejects_past_alloc() {
        assert_eq!(checked_px_offset(128, 0, 0, 128), Some(0));
        assert_eq!(checked_px_offset(128, 6, 4, 128 * 5), Some(4 * 128 + 24));
        assert_eq!(checked_px_offset(128, 0, 5, 128 * 5), None);
        assert_eq!(checked_px_offset(usize::MAX, 1, 1, usize::MAX), None);
    }

    #[test]
    fn unlinked_probe_cannot_become_ready() {
        let probe = probe_unlinked();
        assert!(!probe.linked);
        assert_eq!(
            capabilities_from_probe(&probe, true),
            Err(Reject::CapabilityMissing)
        );
    }
}
