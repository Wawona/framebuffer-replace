//! macOS offscreen path. Software buffers stay labeled as software.
//! Native proof comes only from `render_native`, which allocates an IOSurface,
//! submits a Metal compute kernel, waits, then reads locked CPU bytes.
//! That proof is not written into `DisplaySession`.

use fb_contract::{
    Capabilities, DisplaySession, Evidence, LabAuthorization, OwnerId, PixelFormat, Profile,
    Reject,
};

pub mod hid_map;

pub struct SoftwareBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl SoftwareBuffer {
    pub fn allocate(width: u32, height: u32) -> Result<Self, Reject> {
        if width == 0 || height == 0 {
            return Err(Reject::CapabilityMissing);
        }
        let n = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or(Reject::CapabilityMissing)?;
        Ok(Self {
            width,
            height,
            pixels: vec![0; n],
        })
    }

    pub fn fill_bgra(&mut self, b: u8, g: u8, r: u8, a: u8) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = a;
        }
    }

    pub fn matches_solid(&self, b: u8, g: u8, r: u8, a: u8) -> bool {
        self.pixels.chunks_exact(4).all(|px| px == [b, g, r, a])
    }
}

#[repr(C)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeReport {
    pub width: u32,
    pub height: u32,
    pub bytes_per_row: u32,
    pub alloc_size: u64,
    pub surface_id: u32,
    pub tl: [u8; 4],
    pub tr: [u8; 4],
    pub bl: [u8; 4],
    pub br: [u8; 4],
    pub marker: [u8; 4],
    pub alpha: [u8; 4],
    pub status: i32,
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn fb_native_render(width: u32, height: u32, out: *mut NativeReport) -> i32;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeError {
    NotThisHost,
    BadSize,
    NoDevice,
    Surface,
    Texture,
    Library,
    Pipeline,
    Submit,
    Lock,
    Other(i32),
}

/// GPU completion plus CPU read of the IOSurface. The IOSurface is released
/// before this returns. `surface_id` is the id observed while the object lived.
#[cfg(target_os = "macos")]
pub fn render_native(width: u32, height: u32) -> Result<NativeReport, NativeError> {
    let mut report = NativeReport {
        width: 0,
        height: 0,
        bytes_per_row: 0,
        alloc_size: 0,
        surface_id: 0,
        tl: [0; 4],
        tr: [0; 4],
        bl: [0; 4],
        br: [0; 4],
        marker: [0; 4],
        alpha: [0; 4],
        status: -1,
    };
    let rc = unsafe { fb_native_render(width, height, &mut report) };
    if rc != 0 {
        return Err(match rc {
            1 => NativeError::NoDevice,
            2 => NativeError::Surface,
            3 => NativeError::Texture,
            4 => NativeError::Library,
            5 => NativeError::Pipeline,
            6 => NativeError::Submit,
            7 => NativeError::Lock,
            8 => NativeError::BadSize,
            other => NativeError::Other(other),
        });
    }
    Ok(report)
}

#[cfg(not(target_os = "macos"))]
pub fn render_native(_width: u32, _height: u32) -> Result<NativeReport, NativeError> {
    Err(NativeError::NotThisHost)
}

pub fn activate_keeps_mock(
    session: &mut DisplaySession,
    auth: LabAuthorization,
    owner: OwnerId,
) -> Result<(), Reject> {
    let caps = Capabilities {
        profile: Profile::ModeBMacosDirect,
        os_build_accepted: true,
        can_enumerate: true,
        can_present: true,
        can_rotate: false,
        pixel_format: PixelFormat::Bgra8,
        width: 0,
        height: 0,
    };
    session.inspect(caps)?;
    session.authorize(auth)?;
    session.activate(owner)?;
    if session.evidence() != Evidence::Mock {
        return Err(Reject::IllegalTransition);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_fill_is_not_a_native_report() {
        let mut buf = SoftwareBuffer::allocate(4, 2).unwrap();
        buf.fill_bgra(0x11, 0x22, 0x33, 0xff);
        assert!(buf.matches_solid(0x11, 0x22, 0x33, 0xff));
    }

    #[test]
    fn active_phase_stays_mock() {
        let mut session = DisplaySession::new();
        activate_keeps_mock(&mut session, LabAuthorization(3), OwnerId(9)).unwrap();
        assert_eq!(session.phase(), fb_contract::Phase::Active);
        assert_eq!(session.evidence(), Evidence::Mock);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn iosurface_metal_asymmetric_pixels() {
        assert_eq!(
            render_native(0, 0).unwrap_err(),
            NativeError::BadSize
        );
        let report = render_native(7, 5).expect("native render");
        assert_eq!(report.width, 7);
        assert_eq!(report.height, 5);
        assert!(report.bytes_per_row >= 7 * 4);
        assert!(report.alloc_size >= report.bytes_per_row as u64 * 5);
        assert_ne!(report.surface_id, 0);
        assert_ne!(report.bytes_per_row, 7 * 4, "row stride must exceed tightly packed width");
        // BGRA bytes after a BGRA8Unorm write of float4(r,g,b,a).
        assert_eq!(report.tl, [0, 0, 255, 255]);
        assert_eq!(report.tr, [0, 255, 0, 255]);
        assert_eq!(report.bl, [255, 0, 0, 255]);
        assert_eq!(report.br, [0, 255, 255, 255]);
        assert_eq!(report.marker, [153, 102, 51, 255]);
        assert_eq!(report.alpha[3], 128);
        assert_ne!(report.tl, report.tr);
        assert_ne!(report.tl, report.bl);
        let again = render_native(7, 5).expect("second allocation");
        assert_ne!(again.surface_id, 0);
        assert_eq!(again.tl, report.tl);
        assert_eq!(again.br, report.br);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn private_and_surface_match_oracle() {
        unsafe extern "C" {
            fn fb_gpu_private(
                width: u32,
                height: u32,
                frame: u32,
                packed: *mut u8,
                cap: u32,
                msg: *mut u8,
                msgcap: u32,
            ) -> i32;
            fn fb_gpu_surface(
                width: u32,
                height: u32,
                frame: u32,
                packed: *mut u8,
                cap: u32,
                out_bpr: *mut u32,
                out_id: *mut u32,
                out_alloc: *mut u64,
                msg: *mut u8,
                msgcap: u32,
            ) -> i32;
        }
        let w = 7usize;
        let h = 5usize;
        let mut packed = vec![0u8; w * h * 4];
        let mut msg = [0u8; 240];
        let rc = unsafe {
            fb_gpu_private(7, 5, 6, packed.as_mut_ptr(), packed.len() as u32, msg.as_mut_ptr(), msg.len() as u32)
        };
        assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&msg));
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let got = &packed[i..i + 4];
                let exp = fb_backend_ios_oracle(x, y, w, h, 6);
                assert_eq!(got, exp, "private {x},{y} got {got:?}");
            }
        }
        let mut bpr = 0u32;
        let mut id = 0u32;
        let mut alloc = 0u64;
        let rc = unsafe {
            fb_gpu_surface(
                7, 5, 6, packed.as_mut_ptr(), packed.len() as u32, &mut bpr, &mut id, &mut alloc,
                msg.as_mut_ptr(), msg.len() as u32,
            )
        };
        assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&msg));
        assert!(bpr > 28, "bpr {bpr}");
        assert_ne!(id, 0);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let got = &packed[i..i + 4];
                let exp = fb_backend_ios_oracle(x, y, w, h, 6);
                assert_eq!(got, exp, "surface {x},{y} got {got:?}");
            }
        }
    }

    #[test]
    fn ordinary_display_is_not_ownership() {
        let d = query_ordinary_main_display().expect("cg");
        eprintln!("ordinary id={} {}x{} direct={}", d.id, d.width_px, d.height_px, d.direct_ownership);
        assert!(d.width_px > 0 && d.height_px > 0);
        assert!(!d.direct_ownership);
        assert_ne!(d.id, 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn same_iosurface_id_bounces_to_a_new_object() {
        unsafe {
            crate::bounce_ffi::fb_bounce_reset();
            let px = [9u8, 8, 7, 255];
            let client = crate::bounce_ffi::fb_bounce_alloc(2, 2, px.as_ptr());
            assert!(!client.is_null());
            let first = crate::bounce_ffi::fb_bounce_prepare(client);
            assert_eq!(
                crate::bounce_ffi::fb_bounce_id(first),
                crate::bounce_ffi::fb_bounce_id(client)
            );
            let second = crate::bounce_ffi::fb_bounce_prepare(client);
            assert_ne!(
                crate::bounce_ffi::fb_bounce_id(second),
                crate::bounce_ffi::fb_bounce_id(client)
            );
            let mut got = [0u8; 4];
            assert_eq!(crate::bounce_ffi::fb_bounce_pixel(second, 1, 1, got.as_mut_ptr()), 0);
            assert_eq!(got, px);
            assert!(crate::bounce_ffi::fb_bounce_bytes_copied() >= 16);
            assert!(crate::bounce_ffi::fb_bounce_prepare(std::ptr::null_mut()).is_null());
            crate::bounce_ffi::fb_bounce_release(first);
            crate::bounce_ffi::fb_bounce_release(second);
            crate::bounce_ffi::fb_bounce_release(client);
            crate::bounce_ffi::fb_bounce_reset();
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn rotating_slots_do_not_copy_and_stay_checked_out() {
        unsafe {
            assert_eq!(crate::bounce_ffi::fb_pool_configure(0, 4), -1);
            assert_eq!(crate::bounce_ffi::fb_pool_configure(2, 2), 0);
            let mut gen_a = 0u64;
            let mut gen_b = 0u64;
            let mut gen_c = 0u64;
            let a = crate::bounce_ffi::fb_pool_acquire(&mut gen_a);
            let b = crate::bounce_ffi::fb_pool_acquire(&mut gen_b);
            let c = crate::bounce_ffi::fb_pool_acquire(&mut gen_c);
            assert_ne!(a, 0);
            assert_ne!(a, b);
            assert_ne!(b, c);
            assert_eq!(crate::bounce_ffi::fb_pool_acquire(&mut gen_a), 0);
            let px = [4u8, 5, 6, 255];
            assert_eq!(crate::bounce_ffi::fb_pool_paint(a, px.as_ptr()), 0);
            let mut got = [0u8; 4];
            assert_eq!(crate::bounce_ffi::fb_pool_pixel(a, 0, 1, got.as_mut_ptr()), 0);
            assert_eq!(got, px);
            assert_eq!(crate::bounce_ffi::fb_pool_bytes_copied(), 0);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(a, 0), -1);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(a, gen_a), 0);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(a, gen_a), -1);
            let mut gen_again = 0u64;
            let again = crate::bounce_ffi::fb_pool_acquire(&mut gen_again);
            assert_eq!(again, a);
            assert_ne!(gen_again, gen_a);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(again, gen_a), -1);
            assert_eq!(crate::bounce_ffi::fb_pool_acquire(&mut gen_a), 0);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(c, gen_b), -1);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(c, gen_c), 0);
            assert_eq!(crate::bounce_ffi::fb_pool_configure(3, 3), -2);
            assert_eq!(crate::bounce_ffi::fb_pool_pixel(again, 0, 0, got.as_mut_ptr()), 0);
            crate::bounce_ffi::fb_pool_retire(b);
            assert_ne!(crate::bounce_ffi::fb_pool_acquire(&mut gen_b), b);
            crate::bounce_ffi::fb_pool_shutdown();
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn stale_metal_store_does_not_count_a_copy() {
        unsafe {
            assert_eq!(crate::bounce_ffi::fb_pool_configure(2, 2), 0);
            let mut gen = 0u64;
            let id = crate::bounce_ffi::fb_pool_acquire(&mut gen);
            assert_ne!(id, 0);
            let before = crate::bounce_ffi::fb_pool_bytes_copied();
            let px = [1u8, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255];
            assert_eq!(crate::bounce_ffi::fb_pool_metal_store(id, 0, px.as_ptr(), 2, 2, 8), -1);
            assert_eq!(crate::bounce_ffi::fb_pool_bytes_copied(), before);
            assert_eq!(crate::bounce_ffi::fb_pool_simulated_complete(id, gen), 0);
            crate::bounce_ffi::fb_pool_shutdown();
        }
    }
}

/// Same-id IOSurface bounce. Returns a +1 reference. Not scanout.
#[cfg(target_os = "macos")]
pub fn bounce_prepare(client: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
    unsafe extern "C" {
        fn fb_bounce_prepare(client: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    unsafe { fb_bounce_prepare(client) }
}

#[cfg(target_os = "macos")]
pub fn pool_configure(w: u32, h: u32) -> i32 {
    unsafe extern "C" {
        fn fb_pool_configure(w: u32, h: u32) -> i32;
    }
    unsafe { fb_pool_configure(w, h) }
}

#[cfg(target_os = "macos")]
pub fn pool_acquire(generation: &mut u64) -> u32 {
    unsafe extern "C" {
        fn fb_pool_acquire(generation: *mut u64) -> u32;
    }
    unsafe { fb_pool_acquire(generation) }
}

#[cfg(target_os = "macos")]
pub fn pool_metal_store(id: u32, generation: u64, src: &[u8], w: u32, h: u32, stride: u32) -> i32 {
    unsafe extern "C" {
        fn fb_pool_metal_store(id: u32, generation: u64, src: *const u8, w: u32, h: u32, stride: u32) -> i32;
    }
    unsafe { fb_pool_metal_store(id, generation, src.as_ptr(), w, h, stride) }
}

#[cfg(target_os = "macos")]
pub fn pool_pixel(id: u32, x: u32, y: u32) -> [u8; 4] {
    unsafe extern "C" {
        fn fb_pool_pixel(id: u32, x: u32, y: u32, out: *mut u8) -> i32;
    }
    let mut out = [0u8; 4];
    let rc = unsafe { fb_pool_pixel(id, x, y, out.as_mut_ptr()) };
    assert_eq!(rc, 0);
    out
}

#[cfg(target_os = "macos")]
pub fn pool_complete(id: u32, generation: u64) -> i32 {
    unsafe extern "C" {
        fn fb_pool_simulated_complete(id: u32, generation: u64) -> i32;
    }
    unsafe { fb_pool_simulated_complete(id, generation) }
}

#[cfg(target_os = "macos")]
pub fn pool_bytes_copied() -> u64 {
    unsafe extern "C" {
        fn fb_pool_bytes_copied() -> u64;
    }
    unsafe { fb_pool_bytes_copied() }
}

#[cfg(target_os = "macos")]
pub fn pool_shutdown() {
    unsafe extern "C" {
        fn fb_pool_shutdown();
    }
    unsafe { fb_pool_shutdown() }
}

#[cfg(all(test, target_os = "macos"))]
mod bounce_ffi {
    use std::ffi::c_void;
    unsafe extern "C" {
        pub fn fb_bounce_reset();
        pub fn fb_bounce_alloc(w: u32, h: u32, px: *const u8) -> *mut c_void;
        pub fn fb_bounce_id(s: *mut c_void) -> u32;
        pub fn fb_bounce_pixel(s: *mut c_void, x: u32, y: u32, out: *mut u8) -> i32;
        pub fn fb_bounce_release(s: *mut c_void);
        pub fn fb_bounce_prepare(client: *mut c_void) -> *mut c_void;
        pub fn fb_bounce_bytes_copied() -> u64;
        pub fn fb_pool_configure(w: u32, h: u32) -> i32;
        pub fn fb_pool_acquire(generation: *mut u64) -> u32;
        pub fn fb_pool_paint(id: u32, px: *const u8) -> i32;
        pub fn fb_pool_pixel(id: u32, x: u32, y: u32, out: *mut u8) -> i32;
        pub fn fb_pool_simulated_complete(id: u32, generation: u64) -> i32;
        pub fn fb_pool_metal_store(id: u32, generation: u64, src: *const u8, w: u32, h: u32, stride: u32) -> i32;
        pub fn fb_pool_retire(id: u32);
        pub fn fb_pool_bytes_copied() -> u64;
        pub fn fb_pool_shutdown();
    }
}

/// Ordinary CoreGraphics pixels. `direct_ownership` stays false.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryDisplay {
    pub id: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub direct_ownership: bool,
}

#[cfg(target_os = "macos")]
pub fn query_ordinary_main_display() -> Result<OrdinaryDisplay, i32> {
    unsafe extern "C" {
        fn fb_macos_main_display(id: *mut u32, w: *mut u32, h: *mut u32) -> i32;
    }
    let mut id = 0u32;
    let mut w = 0u32;
    let mut h = 0u32;
    let rc = unsafe { fb_macos_main_display(&mut id, &mut w, &mut h) };
    if rc != 0 {
        return Err(rc);
    }
    Ok(OrdinaryDisplay {
        id,
        width_px: w,
        height_px: h,
        direct_ownership: false,
    })
}

#[cfg(target_os = "macos")]
fn fb_backend_ios_oracle(x: usize, y: usize, w: usize, h: usize, frame: u8) -> [u8; 4] {
    fb_contract_oracle(x, y, w, h, frame)
}

fn fb_contract_oracle(x: usize, y: usize, w: usize, h: usize, frame: u8) -> [u8; 4] {
    if x == 0 && y == 0 { return [0, 0, 255, 255]; }
    if x + 1 == w && y == 0 { return [0, 255, 0, 255]; }
    if x == 0 && y + 1 == h { return [255, 0, 0, 255]; }
    if x + 1 == w && y + 1 == h { return [0, 255, 255, 255]; }
    if x == 2 && y + 2 == h { return [153, 102, 51, 255]; }
    if x == 4 && y == 2 { return [0, 0, frame, 255]; }
    if x == 3 && y > 0 && y + 1 < h { return [77, 51, 26, 128]; }
    [0, 0, 0, 255]
}
