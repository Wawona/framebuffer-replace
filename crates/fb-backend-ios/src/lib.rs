//! iOS backend boundary for iomfb-rs. This crate does not vendor that library.
//! Physical display ownership is not implied by a successful compile.

use fb_contract::{Capabilities, PixelFormat, Profile, Reject};

/// Pinned independent dependency. Update only when the pin changes on purpose.
pub const IOMFB_RS_REPOSITORY: &str = "https://github.com/Wawona/iomfb-rs";
pub const IOMFB_RS_COMMIT: &str = "7d952c5bfd2ee791a5abc6a9be40f8d6951fa339";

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
fn put_px(base: *mut u8, bpr: usize, x: usize, y: usize, px: [u8; 4]) {
    unsafe {
        let p = base.add(y * bpr + x * 4);
        std::ptr::copy_nonoverlapping(px.as_ptr(), p, 4);
    }
}

#[cfg(target_os = "ios")]
fn get_px(base: *const u8, bpr: usize, x: usize, y: usize) -> [u8; 4] {
    let mut px = [0u8; 4];
    unsafe {
        std::ptr::copy_nonoverlapping(base.add(y * bpr + x * 4), px.as_mut_ptr(), 4);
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
    put_px(base, bpr, 0, 0, tl);
    put_px(base, bpr, w - 1, 0, tr);
    put_px(base, bpr, 0, h - 1, bl);
    put_px(base, bpr, w - 1, h - 1, br);
    put_px(base, bpr, 2, h - 2, marker);
    put_px(base, bpr, 3, 1, alpha);
    let got_tl = get_px(base, bpr, 0, 0);
    let got_tr = get_px(base, bpr, w - 1, 0);
    let got_bl = get_px(base, bpr, 0, h - 1);
    let got_br = get_px(base, bpr, w - 1, h - 1);
    let got_mk = get_px(base, bpr, 2, h - 2);
    let got_al = get_px(base, bpr, 3, 1);
    unsafe { iosurface_unlock(raw) };
    drop(surface);
    format!(
        "FRAME fb-probe-3 w={width} h={height} bpr={bpr} id={id} fourcc={fourcc:08x} tl={got_tl:?} tr={got_tr:?} bl={got_bl:?} br={got_br:?} marker={got_mk:?} alpha={got_al:?} present=not_called released=1"
    )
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
unsafe fn iosurface_base(raw: *mut core::ffi::c_void) -> *mut u8 {
    unsafe extern "C" {
        fn IOSurfaceGetBaseAddress(buffer: *mut core::ffi::c_void) -> *mut u8;
    }
    unsafe { IOSurfaceGetBaseAddress(raw) }
}

/// C string for the lab tipa. Does not present to the panel.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn fb_ios_probe_json(buf: *mut i8, cap: usize) -> i32 {
    if buf.is_null() || cap < 8 {
        return -1;
    }
    let text = paint_iosurface();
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
    fn unlinked_probe_cannot_become_ready() {
        let probe = probe_unlinked();
        assert!(!probe.linked);
        assert_eq!(
            capabilities_from_probe(&probe, true),
            Err(Reject::CapabilityMissing)
        );
    }
}
