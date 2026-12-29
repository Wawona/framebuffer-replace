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

/// Default iOS channel in the pinned iomfb-rs. This is not an IOMFB userclient.
///
/// `GpuSwapchain::present` calls `Display::present_iosurface`, which calls
/// `swap_begin`, `swap_set_layer`, and `swap_end`. On `Channel::TrollStore`
/// those land in `userland::Userland`: an atomic token and a stored pointer.
/// `swap_end` invokes `PresentFn` only when one was registered. Nothing here
/// calls `IOMobileFramebufferSwapSetLayer`. `restore` clears that pointer and
/// may call the same callback with a null surface. Jailbreak `GetMainDisplay`
/// is a different endpoint and is not claimed by this report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IosUserspaceEndpoint {
    pub submission: &'static str,
    pub restore: &'static str,
}

pub fn ios_trollstore_endpoint() -> IosUserspaceEndpoint {
    IosUserspaceEndpoint {
        submission: "unavailable: userland pointer store, no IOConnect",
        restore: "unavailable: clears the stored pointer, no panel restore",
    }
}

/// One compositor surface inside a composed frame. Not a Wayland object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfacePiece {
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub width: u32,
    pub height: u32,
}

/// Owned composed pixels. Metadata alone is not this resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposedOutput {
    pub output_id: u64,
    pub frame_id: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: PixelFormat,
    pub pixels: Vec<u8>,
    /// IOSurface id when the frame was stored in a pool slot. Zero means no native resource.
    pub native_id: u64,
    /// Pool generation that owns `native_id`. Zero when `native_id` is zero.
    pub native_generation: u64,
}

/// Frame handed from the compositor to an output backend.
/// The caller keeps the pixel storage. This struct does not own a GPU resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposedFrame {
    pub output_id: u64,
    pub frame_id: u64,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub damage_x: u32,
    pub damage_y: u32,
    pub damage_w: u32,
    pub damage_h: u32,
    pub surfaces: Vec<SurfacePiece>,
}

/// Test output. `native_scanout` is always false.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoffOutcome {
    Rejected { frame_id: u64 },
    /// Explicit simulation. Not a native completion event.
    SimulatedComplete { frame_id: u64 },
}

#[derive(Debug)]
pub struct TestOutput {
    pub accepted_ids: Vec<u64>,
    pub native_scanout: bool,
    pub session_active: bool,
}

impl TestOutput {
    pub fn new() -> Self {
        Self {
            accepted_ids: Vec::new(),
            native_scanout: false,
            session_active: false,
        }
    }

    /// Records the frame id and rejects. Does not take the pixels.
    pub fn submit_output(&mut self, frame: &ComposedOutput) -> HandoffOutcome {
        self.accepted_ids.push(frame.frame_id);
        self.session_active = false;
        self.native_scanout = false;
        HandoffOutcome::Rejected {
            frame_id: frame.frame_id,
        }
    }

    /// Records the frame id and rejects. Does not take the frame.
    pub fn submit(&mut self, frame: &ComposedFrame) -> HandoffOutcome {
        self.accepted_ids.push(frame.frame_id);
        self.session_active = false;
        self.native_scanout = false;
        HandoffOutcome::Rejected {
            frame_id: frame.frame_id,
        }
    }

    pub fn simulate_complete(&self, frame_id: u64) -> HandoffOutcome {
        HandoffOutcome::SimulatedComplete { frame_id }
    }
}

impl Default for TestOutput {
    fn default() -> Self {
        Self::new()
    }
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

    #[test]
    fn composed_handoff_rejects_without_scanout() {
        let frame = ComposedFrame {
            output_id: 1,
            frame_id: 9,
            width: 20,
            height: 10,
            format: PixelFormat::Bgra8,
            damage_x: 0,
            damage_y: 0,
            damage_w: 20,
            damage_h: 10,
            surfaces: vec![
                SurfacePiece { id: 1, x: 0, y: 0, z: 0, width: 10, height: 10 },
                SurfacePiece { id: 2, x: 4, y: 2, z: 1, width: 8, height: 6 },
            ],
        };
        let mut out = TestOutput::new();
        let result = out.submit(&frame);
        assert_eq!(result, HandoffOutcome::Rejected { frame_id: 9 });
        assert!(!out.native_scanout);
        assert!(!out.session_active);
        assert_eq!(frame.frame_id, 9);
        assert_eq!(frame.surfaces.len(), 2);
        assert!(frame.surfaces[1].z > frame.surfaces[0].z);
        match out.simulate_complete(9) {
            HandoffOutcome::SimulatedComplete { frame_id } => assert_eq!(frame_id, 9),
            HandoffOutcome::Rejected { .. } => panic!("simulate"),
        }
        assert!(!out.native_scanout);
    }

    #[test]
    fn trollstore_endpoint_is_not_a_submit() {
        let end = ios_trollstore_endpoint();
        assert!(end.submission.starts_with("unavailable"));
        assert!(end.restore.starts_with("unavailable"));
        assert!(!end.submission.contains("IOMobileFramebufferSwapSetLayer"));
    }

    #[test]
    fn stop_is_not_live_graphical_restore() {
        let mut session = DisplaySession::new();
        session.inspect(ready_caps()).unwrap();
        session.authorize(LabAuthorization(1)).unwrap();
        session.activate(OwnerId(2)).unwrap();
        session.stop().unwrap();
        assert_eq!(session.phase(), Phase::Stopped);
        assert_eq!(session.owner(), None);
        assert_eq!(session.evidence(), Evidence::Mock);
    }
}
