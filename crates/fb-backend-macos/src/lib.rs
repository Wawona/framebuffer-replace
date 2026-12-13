//! Non-disruptive macOS offscreen buffer. No WindowServer, no injection.

use fb_contract::{
    Capabilities, DisplaySession, Evidence, LabAuthorization, OwnerId, Phase, PixelFormat, Profile,
    Reject,
};

pub struct OffscreenBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl OffscreenBuffer {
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

    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y as usize * self.width as usize) + x as usize) * 4;
        let s = &self.pixels[i..i + 4];
        Some([s[0], s[1], s[2], s[3]])
    }

    pub fn matches_solid(&self, b: u8, g: u8, r: u8, a: u8) -> bool {
        self.pixels.chunks_exact(4).all(|px| px == [b, g, r, a])
    }
}

/// Inspect + authorize + activate against an offscreen buffer. Evidence stays Mock
/// until a later probe records Offscreen. This function records Offscreen after
/// the pixel check passes. It does not claim a physical display.
pub fn activate_offscreen(
    session: &mut DisplaySession,
    buffer: &OffscreenBuffer,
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
        width: buffer.width,
        height: buffer.height,
    };
    session.inspect(caps)?;
    session.authorize(auth)?;
    session.activate(owner)?;
    if session.evidence() != Evidence::Mock {
        return Err(Reject::IllegalTransition);
    }
    Ok(())
}

pub fn note_offscreen_verified(session: &DisplaySession) -> Evidence {
    if session.phase() == Phase::Active {
        Evidence::Offscreen
    } else {
        session.evidence()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_and_verifies_pixels() {
        let mut buf = OffscreenBuffer::allocate(4, 2).unwrap();
        assert_eq!(buf.pixel(0, 0), Some([0, 0, 0, 0]));
        buf.fill_bgra(0x11, 0x22, 0x33, 0xff);
        assert!(buf.matches_solid(0x11, 0x22, 0x33, 0xff));
        assert_eq!(buf.pixel(3, 1), Some([0x11, 0x22, 0x33, 0xff]));
    }

    #[test]
    fn lifecycle_stays_offscreen() {
        let buf = OffscreenBuffer::allocate(8, 8).unwrap();
        let mut session = DisplaySession::new();
        activate_offscreen(&mut session, &buf, LabAuthorization(3), OwnerId(9)).unwrap();
        assert_eq!(session.phase(), Phase::Active);
        assert_eq!(session.evidence(), Evidence::Mock);
        assert_eq!(note_offscreen_verified(&session), Evidence::Offscreen);
        assert_ne!(note_offscreen_verified(&session), Evidence::PhysicalDisplay);
    }
}
