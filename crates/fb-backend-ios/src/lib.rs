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

/// Host builds do not link iomfb-rs. Device builds must call `probe_linked`
/// only after the static archive is actually on the link line.
pub fn probe_unlinked() -> NativeProbe {
    NativeProbe {
        linked: false,
        can_present: false,
        detail: "iomfb-rs is not linked; present capability is absent",
    }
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
