# framebuffer-replace

Optional Mode B direct-display contracts for Wawona. Not a Linux compatibility
layer. Not a mandatory Mode A dependency. Not iLand.

Mode A (rootless host windows) stays the default. Nothing in this repository
activates a display unless a caller passes `LabAuthorization` and then
`activate`.

## Status

| Item | State |
|---|---|
| Local workspace | written, not compiled (Exact macOS build owns the heavy lane) |
| GitHub `Wawona/framebuffer-replace` | not created. `gh` is not installed on this host |
| Physical display ownership | not attempted |
| Mode A binary isolation | not measured. This tree is not a Wawona Cargo dependency |

## Source inventory (inspection only, nothing copied)

| Source | Commit seen | Class | Migrated |
|---|---|---|---|
| `iLand` `docs/mode-b/baremetal-display-spi-25F80.md` | `fb5e04a` | B, historical research for macOS 26.5.1 build 25F80, arm64 | no |
| `iLand/crates/wwn-iland-iomfb` | `fb5e04a` | C, native iOS framebuffer glue | no |
| `wwn-iomfb-rs` (`include/iomfb.h`, ffi) | `7d952c5` | C. Reconstructed IOMFB ABI. TrollStore vs jailbreak are different channels | no |
| `Wawona` rootless Metal present | `5dabe044` plus uncommitted present edits | D, Mode A. Stays in Wawona | no |
| iLand DRM / GBM emulation | not copied | F | no |

The 25F80 note records private SkyLight behavior as version-specific. It is
not proof that the same calls work on a later OS. This repository does not
contain extracted dyld images or Apple frameworks.

## Contract

`crates/fb-contract` owns lifecycle and frame outcomes only:

Unavailable, Inspecting, Ready, Authorized, Active, Degraded, Recovering,
Stopped, Failed.

Unsupported builds and missing present capability fail closed. A second owner
cannot replace the first. `FrameOutcome::Submitted` is not display. A content
id accepts one terminal outcome. Row origin is per producer.

Native macOS and iOS backends are not implemented. Privileged display
replacement is not automated.
