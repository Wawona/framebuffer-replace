//! macOS offscreen path. Software buffers stay labeled as software.
//! Native proof comes only from `render_native`, which allocates an IOSurface,
//! submits a Metal compute kernel, waits, then reads locked CPU bytes.
//! That proof is not written into `DisplaySession`.

use fb_contract::{
    Capabilities, DisplaySession, Evidence, LabAuthorization, OwnerId, PixelFormat, Profile,
    Reject,
};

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
}
