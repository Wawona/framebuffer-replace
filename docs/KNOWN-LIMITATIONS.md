# Known limitations (experimental)

## Product scope

- **framebuffer-replace** is a direct-display **contract and optional backends**
  layer. It is not the Wawona compositor, not Desktop Replacement UI, and not a
  complete Mode B product.
- **`fb-contract` today** implements lifecycle policy only. Native macOS and iOS
  backends are not shipped in this repository yet.
- **`Phase::Active` with `Evidence::Mock`** does not mean a physical display is
  owned. Submission (`FrameOutcome::Submitted`) is not presentation.

## macOS

- Historical SkyLight / CoreDisplay notes (e.g. iLand `baremetal-display-spi-25F80`)
  are **version-specific research**. They are not a compatibility promise for your
  OS build.
- Experimental tarballs must not include WindowServer teardown, watchdog
  manipulation, or `DYLD_INSERT_LIBRARIES` automation.
- SIP-on **Mode A** Wawona remains the default macOS experience. Direct-display
  consumers belong on desktop-host or explicit lab installs only.

## iOS

- **TrollStore** and **jailbreak** are different channels (see iomfb-rs
  `docs/CHANNELS.md`). A package built for one may not work on the other without
  rebuilding and re-testing.
- TrollStore install does not guarantee **physical framebuffer** access. SpringBoard
  may still composite the app window.
- **Do not** claim support for devices or iOS versions absent from the release
  manifest `supported_os_builds` and compatibility matrix.
- Store / TestFlight **Mode A** builds must never bundle these libraries.

## Dependencies

- **iomfb-rs** is a separate repository. Pin commits in the release manifest when
  linked. Do not copy its sources into framebuffer-replace packages without a
  license-compatible attribution plan (prefer dynamic link + deb depends).

## Unsupported

- Exploit chains, entitlement bypass tools, AMFI patches, and security research
  utilities are out of scope for packaging.
- Linux DRM emulation, wasm runtimes, and container engines are explicitly excluded.