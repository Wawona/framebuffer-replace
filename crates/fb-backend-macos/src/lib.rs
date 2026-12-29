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

    #[cfg(target_os = "macos")]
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
        let _guard = BOUNCE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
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
            assert_eq!(crate::bounce_ffi::fb_bounce_pixel(second, 2, 0, got.as_mut_ptr()), -1);
            assert_eq!(crate::bounce_ffi::fb_bounce_pixel(second, 0, u32::MAX, got.as_mut_ptr()), -1);
            assert!(crate::bounce_ffi::fb_bounce_alloc(u32::MAX, 2, px.as_ptr()).is_null());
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
        let pool = PoolSession::new();
        assert_eq!(pool.configure(0, 4), -1);
        assert_eq!(pool.configure(2, 2), 0);
        let mut gen_a = 0u64;
        let mut gen_b = 0u64;
        let mut gen_c = 0u64;
        let a = pool.acquire(&mut gen_a);
        let b = pool.acquire(&mut gen_b);
        let c = pool.acquire(&mut gen_c);
        assert_ne!(a, 0);
        assert_ne!(a, b);
        assert_ne!(b, c);
        let mut unused = 0;
        assert_eq!(pool.acquire(&mut unused), 0);
        let px = [4u8, 5, 6, 255];
        let before = pool.bytes_copied();
        assert_eq!(pool.paint(a, px), 0);
        assert_eq!(pool.pixel(a, 0, 1), Ok(px));
        assert_eq!(pool.bytes_copied(), before);
        assert_eq!(pool.complete(a, 0), -1);
        assert_eq!(pool.complete(a, gen_a), 0);
        assert_eq!(pool.complete(a, gen_a), -1);
        let mut gen_again = 0u64;
        let again = pool.acquire(&mut gen_again);
        assert_eq!(again, a);
        assert_ne!(gen_again, gen_a);
        assert_eq!(pool.complete(again, gen_a), -1);
        assert_eq!(pool.acquire(&mut unused), 0);
        assert_eq!(pool.complete(c, gen_b), -1);
        assert_eq!(pool.complete(c, gen_c), 0);
        assert_eq!(pool.configure(3, 3), -2);
        assert!(pool.pixel(again, 0, 0).is_ok());
        pool.retire(b);
        assert_ne!(pool.acquire(&mut unused), b);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn stale_metal_store_does_not_count_a_copy() {
        let pool = PoolSession::new();
        assert_eq!(pool.configure(2, 2), 0);
        let mut gen = 0u64;
        let id = pool.acquire(&mut gen);
        assert_ne!(id, 0);
        let before = pool.bytes_copied();
        let px = [1u8, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255];
        assert_eq!(pool.metal_store(id, 0, &px, 2, 2, 8), -1);
        assert_eq!(pool.bytes_copied(), before);
        assert_eq!(pool.complete(id, gen), 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn invalid_pool_layout_and_pixels_fail_without_copy() {
        let pool = PoolSession::new();
        assert_eq!(pool.configure(u32::MAX, 2), -1);
        assert_eq!(pool.configure(16384, 16384), -1);
        assert_eq!(render_native(u32::MAX, 4), Err(NativeError::BadSize));
        assert_eq!(pool.configure(2, 2), 0);
        let mut gen = 0;
        let id = pool.acquire(&mut gen);
        assert_ne!(id, 0);
        let before = pool.bytes_copied();
        assert_eq!(pool.metal_store(id, gen, &[0; 15], 2, 2, 8), -1);
        assert_eq!(pool.metal_store(id, gen, &[0; 16], 2, 2, 4), -1);
        assert_eq!(pool.metal_store(id, gen, &[0; 16], u32::MAX, 2, 8), -1);
        assert_eq!(pool.metal_store(id, gen, &[0; 16], 2, 2, u32::MAX), -1);
        assert_eq!(pool.metal_store(id, gen, &[0; 16], 1, 2, 8), -1);
        // A direct C-boundary short buffer is refused as well (not just Rust).
        assert_eq!(unsafe { pool_ffi::fb_pool_metal_store(id, gen, [0; 15].as_ptr(), 15, 2, 2, 8) }, -1);
        assert!(pool.pixel(id, 2, 0).is_err());
        assert!(pool.pixel(id, 0, u32::MAX).is_err());
        assert_eq!(pool.bytes_copied(), before);
        let px = [1u8, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255];
        assert_eq!(pool.metal_store(id, gen, &px, 2, 2, 8), 0);
        assert_eq!(pool.pixel(id, 1, 1), Ok([1, 2, 3, 255]));
        assert_eq!(pool.complete(id, gen), 0);
        assert!(pool.pixel(id, 0, 0).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn concurrent_owner_cannot_clear_inflight_pool() {
        let pool = PoolSession::new();
        assert_eq!(pool.configure(2, 2), 0);
        let mut gen = 0;
        let id = pool.acquire(&mut gen);
        assert_ne!(id, 0);
        // A second caller cannot get a token to configure or shut down the
        // singleton while a live owner exists.
        assert!(std::thread::spawn(|| PoolSession::try_new().is_none()).join().unwrap());
        assert_eq!(pool.configure(3, 3), -2);
        assert_eq!(pool.paint(id, [5, 6, 7, 255]), 0);
        assert_eq!(pool.pixel(id, 1, 1), Ok([5, 6, 7, 255]));
        assert_eq!(pool.complete(id, gen), 0);
        drop(pool);
        // A fresh owner is admitted after Drop. Other tests may acquire
        // the lock first, so wait rather than assert a racy try_lock.
        std::thread::spawn(move || {
            let next = PoolSession::new();
            assert_eq!(next.configure(2, 2), 0);
            let mut next_gen = 0;
            let next_id = next.acquire(&mut next_gen);
            assert_ne!(next_id, 0);
            assert_ne!(next_gen, gen);
            assert_eq!(next.complete(next_id, gen), -1);
            assert_eq!(next.complete(next_id, next_gen), 0);
        }).join().unwrap();
    }
}

#[cfg(target_os = "macos")]
static BOUNCE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Same-id IOSurface bounce. Returns a +1 reference. Not scanout.
///
/// # Safety
/// A non-null `client` must be a live, non-planar BGRA IOSurfaceRef whose
/// lifetime and contents the caller controls for the duration of this call.
/// The caller must release the returned +1 reference. Do not call raw native
/// bounce functions outside the shared lock.
#[cfg(target_os = "macos")]
pub unsafe fn bounce_prepare(client: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
    unsafe extern "C" {
        fn fb_bounce_prepare(client: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    let _guard = BOUNCE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    unsafe { fb_bounce_prepare(client) }
}

#[cfg(target_os = "macos")]
static POOL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Exclusive ownership of the process-wide lab pool. This token is !Send
/// and !Sync, so even a shared reference cannot enter native code on a
/// second thread. Native calls are available
/// only through the owner; Drop releases every slot before the lock is
/// unlocked (also on a Rust test panic). Holding the guard for the whole
/// lifecycle prevents a second caller from tearing down a borrowed surface.
///
/// ```compile_fail
/// use fb_backend_macos::PoolSession;
/// let owner = PoolSession::new();
/// std::thread::spawn(move || drop(owner));
/// ```
/// ```compile_fail
/// use fb_backend_macos::PoolSession;
/// let owner = PoolSession::new();
/// std::thread::scope(|scope| { scope.spawn(|| owner.bytes_copied()); });
/// ```
#[cfg(target_os = "macos")]
pub struct PoolSession {
    _guard: std::sync::MutexGuard<'static, ()>,
    _thread_bound: std::marker::PhantomData<std::rc::Rc<()>>,
}

#[cfg(target_os = "macos")]
impl PoolSession {
    /// Wait until the singleton is available. Do not nest owners on one thread.
    pub fn new() -> Self {
        Self { _guard: POOL_LOCK.lock().unwrap_or_else(|p| p.into_inner()), _thread_bound: std::marker::PhantomData }
    }
    /// Nonblocking admission. A second owner cannot configure or shut down
    /// the pool while a session exists.
    pub fn try_new() -> Option<Self> {
        let guard = match POOL_LOCK.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::WouldBlock) => return None,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        };
        Some(Self { _guard: guard, _thread_bound: std::marker::PhantomData })
    }
    pub fn configure(&self, w: u32, h: u32) -> i32 {
        unsafe { pool_ffi::fb_pool_configure(w, h) }
    }
    pub fn acquire(&self, generation: &mut u64) -> u32 {
        unsafe { pool_ffi::fb_pool_acquire(generation) }
    }
    pub fn metal_store(&self, id: u32, generation: u64, src: &[u8], w: u32, h: u32, stride: u32) -> i32 {
        let Some(row) = w.checked_mul(4) else { return -1; };
        let Some(required) = (stride as usize).checked_mul(h as usize) else { return -1; };
        if w == 0 || h == 0 || stride < row || stride % 4 != 0 || src.len() < required {
            return -1;
        }
        unsafe { pool_ffi::fb_pool_metal_store(id, generation, src.as_ptr(), src.len(), w, h, stride) }
    }
    pub fn pixel(&self, id: u32, x: u32, y: u32) -> Result<[u8; 4], i32> {
        let mut out = [0u8; 4];
        let rc = unsafe { pool_ffi::fb_pool_pixel(id, x, y, out.as_mut_ptr()) };
        if rc == 0 { Ok(out) } else { Err(rc) }
    }
    pub fn complete(&self, id: u32, generation: u64) -> i32 {
        unsafe { pool_ffi::fb_pool_simulated_complete(id, generation) }
    }
    pub fn bytes_copied(&self) -> u64 {
        unsafe { pool_ffi::fb_pool_bytes_copied() }
    }
    #[cfg(test)]
    fn paint(&self, id: u32, pixel: [u8; 4]) -> i32 {
        unsafe { pool_ffi::fb_pool_paint(id, pixel.as_ptr()) }
    }
    #[cfg(test)]
    fn retire(&self, id: u32) {
        unsafe { pool_ffi::fb_pool_retire(id) }
    }
}

#[cfg(target_os = "macos")]
impl Default for PoolSession {
    fn default() -> Self { Self::new() }
}

#[cfg(target_os = "macos")]
impl Drop for PoolSession {
    fn drop(&mut self) {
        unsafe { pool_ffi::fb_pool_shutdown(); }
    }
}

#[cfg(target_os = "macos")]
mod pool_ffi {
    unsafe extern "C" {
        pub fn fb_pool_configure(w: u32, h: u32) -> i32;
        pub fn fb_pool_acquire(generation: *mut u64) -> u32;
        pub fn fb_pool_pixel(id: u32, x: u32, y: u32, out: *mut u8) -> i32;
        pub fn fb_pool_simulated_complete(id: u32, generation: u64) -> i32;
        pub fn fb_pool_metal_store(id: u32, generation: u64, src: *const u8, src_len: usize, w: u32, h: u32, stride: u32) -> i32;
        pub fn fb_pool_bytes_copied() -> u64;
        pub fn fb_pool_shutdown();
        #[cfg(test)]
        pub fn fb_pool_paint(id: u32, px: *const u8) -> i32;
        #[cfg(test)]
        pub fn fb_pool_retire(id: u32);
    }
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
