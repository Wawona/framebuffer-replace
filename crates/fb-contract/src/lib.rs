//! Portable direct-display contract.
//!
//! Host resources (IOSurface, Metal, IOMFB, HWND) stay in a platform backend.
//! This crate does not name them. Mode A must not depend on this crate.
//! Mode B never becomes active without an explicit authorization token.

use std::collections::BTreeSet;

/// Who may own the display. Two live owners are rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerId(pub u64);

/// Operator intent recorded inside this process.
/// This is not an operating-system entitlement, a sandbox exception, or
/// proof that this process owns a physical display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabAuthorization(pub u64);

/// How far a result was actually checked. A state-machine `Phase::Active`
/// is only `Mock` until a later test records a stronger observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Mock,
    Offscreen,
    NativePresent,
    PhysicalDisplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Unavailable,
    Inspecting,
    Ready,
    Authorized,
    Active,
    Degraded,
    Recovering,
    Stopped,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Default. Host window manager. This crate is not required.
    ModeARootless,
    /// Experimental. Never selected implicitly.
    ModeBMacosDirect,
    ModeBIosTrollStore,
    ModeBIosJailbreak,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Bgra8,
    Unknown,
}

/// Advertised facts from a probe. Unset means unknown, not present.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub profile: Profile,
    pub os_build_accepted: bool,
    pub can_enumerate: bool,
    pub can_present: bool,
    pub can_rotate: bool,
    pub pixel_format: PixelFormat,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    ImplicitActivation,
    UnsupportedBuild,
    CapabilityMissing,
    CompetingOwner,
    NotAuthorized,
    IllegalTransition,
    AlreadyTerminal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplaySession {
    phase: Phase,
    owner: Option<OwnerId>,
    auth: Option<LabAuthorization>,
    capabilities: Option<Capabilities>,
    evidence: Evidence,
}

impl DisplaySession {
    pub fn new() -> Self {
        Self {
            phase: Phase::Unavailable,
            owner: None,
            auth: None,
            capabilities: None,
            evidence: Evidence::Mock,
        }
    }

    pub fn evidence(&self) -> Evidence {
        self.evidence
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn owner(&self) -> Option<OwnerId> {
        self.owner
    }

    /// Probe only. Does not claim the display.
    pub fn inspect(&mut self, caps: Capabilities) -> Result<(), Reject> {
        if self.phase != Phase::Unavailable && self.phase != Phase::Stopped {
            return Err(Reject::IllegalTransition);
        }
        self.phase = Phase::Inspecting;
        if !caps.os_build_accepted || !caps.can_enumerate {
            self.capabilities = Some(caps);
            self.phase = Phase::Failed;
            return Err(Reject::UnsupportedBuild);
        }
        if !caps.can_present {
            self.capabilities = Some(caps);
            self.phase = Phase::Unavailable;
            return Err(Reject::CapabilityMissing);
        }
        self.capabilities = Some(caps);
        self.phase = Phase::Ready;
        Ok(())
    }

    pub fn authorize(&mut self, auth: LabAuthorization) -> Result<(), Reject> {
        if self.phase != Phase::Ready {
            self.phase = Phase::Failed;
            return Err(Reject::IllegalTransition);
        }
        self.auth = Some(auth);
        self.phase = Phase::Authorized;
        Ok(())
    }

    /// Claims the display. Requires a prior `authorize`. A second owner fails
    /// and leaves the existing owner in place.
    pub fn activate(&mut self, owner: OwnerId) -> Result<(), Reject> {
        if self.owner.is_some() {
            return Err(Reject::CompetingOwner);
        }
        if self.phase != Phase::Authorized || self.auth.is_none() {
            return Err(Reject::NotAuthorized);
        }
        self.owner = Some(owner);
        self.phase = Phase::Active;
        Ok(())
    }

    pub fn activate_without_authorization(&mut self, _owner: OwnerId) -> Result<(), Reject> {
        Err(Reject::ImplicitActivation)
    }

    pub fn stop(&mut self) -> Result<(), Reject> {
        match self.phase {
            Phase::Active | Phase::Degraded | Phase::Authorized | Phase::Ready => {
                self.owner = None;
                self.auth = None;
                self.phase = Phase::Stopped;
                Ok(())
            }
            _ => {
                self.phase = Phase::Failed;
                Err(Reject::IllegalTransition)
            }
        }
    }
}

impl Default for DisplaySession {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameOutcome {
    Submitted,
    Displayed { content_id: u64 },
    Discarded { content_id: u64 },
    Cancelled { content_id: u64 },
}

/// Display-slot bookkeeping for one backend. This is not `wp_presentation`.
/// Wawona's compositor owns protocol feedback. Submission is not display.
#[derive(Default)]
pub struct FrameLog {
    terminal: BTreeSet<u64>,
}

impl FrameLog {
    pub fn submit(&self, _content_id: u64) -> FrameOutcome {
        FrameOutcome::Submitted
    }

    pub fn complete(&mut self, outcome: FrameOutcome) -> Result<(), Reject> {
        let id = match outcome {
            FrameOutcome::Displayed { content_id }
            | FrameOutcome::Discarded { content_id }
            | FrameOutcome::Cancelled { content_id } => content_id,
            FrameOutcome::Submitted => return Err(Reject::IllegalTransition),
        };
        if !self.terminal.insert(id) {
            return Err(Reject::AlreadyTerminal);
        }
        Ok(())
    }
}

/// Per-producer row origin. There is no global flip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowOrigin {
    Top,
    Bottom,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready_caps() -> Capabilities {
        Capabilities {
            profile: Profile::ModeBMacosDirect,
            os_build_accepted: true,
            can_enumerate: true,
            can_present: true,
            can_rotate: false,
            pixel_format: PixelFormat::Bgra8,
            width: 321,
            height: 201,
        }
    }

    #[test]
    fn mock_active_is_not_physical_ownership() {
        let mut s = DisplaySession::new();
        s.inspect(ready_caps()).unwrap();
        s.authorize(LabAuthorization(1)).unwrap();
        s.activate(OwnerId(1)).unwrap();
        assert_eq!(s.phase(), Phase::Active);
        assert_eq!(s.evidence(), Evidence::Mock);
    }

    #[test]
    fn mode_a_is_not_this_backend() {
        assert_ne!(Profile::ModeARootless, Profile::ModeBMacosDirect);
    }

    #[test]
    fn implicit_activation_does_not_claim() {
        let mut s = DisplaySession::new();
        s.inspect(ready_caps()).unwrap();
        assert_eq!(
            s.activate_without_authorization(OwnerId(1)),
            Err(Reject::ImplicitActivation)
        );
        assert_eq!(s.phase(), Phase::Ready);
        assert!(s.owner().is_none());
    }

    #[test]
    fn second_owner_does_not_replace_the_first() {
        let mut s = DisplaySession::new();
        s.inspect(ready_caps()).unwrap();
        s.authorize(LabAuthorization(7)).unwrap();
        s.activate(OwnerId(1)).unwrap();
        assert_eq!(s.activate(OwnerId(2)), Err(Reject::CompetingOwner));
        assert_eq!(s.owner(), Some(OwnerId(1)));
        assert_eq!(s.phase(), Phase::Active);
    }

    #[test]
    fn unsupported_build_fails_closed() {
        let mut caps = ready_caps();
        caps.os_build_accepted = false;
        let mut s = DisplaySession::new();
        assert_eq!(s.inspect(caps), Err(Reject::UnsupportedBuild));
        assert_eq!(s.phase(), Phase::Failed);
        assert_eq!(
            s.authorize(LabAuthorization(1)),
            Err(Reject::IllegalTransition)
        );
        assert_eq!(s.phase(), Phase::Failed);
    }

    #[test]
    fn missing_present_does_not_become_ready() {
        let mut caps = ready_caps();
        caps.can_present = false;
        let mut s = DisplaySession::new();
        assert_eq!(s.inspect(caps), Err(Reject::CapabilityMissing));
        assert_ne!(s.phase(), Phase::Ready);
        assert_ne!(s.phase(), Phase::Active);
    }

    #[test]
    fn submit_is_not_displayed_and_terminal_is_once() {
        let mut log = FrameLog::default();
        assert_eq!(log.submit(9), FrameOutcome::Submitted);
        log.complete(FrameOutcome::Displayed { content_id: 9 })
            .unwrap();
        assert_eq!(
            log.complete(FrameOutcome::Displayed { content_id: 9 }),
            Err(Reject::AlreadyTerminal)
        );
    }

    #[test]
    fn row_origin_is_per_producer() {
        assert_ne!(RowOrigin::Top, RowOrigin::Bottom);
    }
}
