# FRAMEBUFFER-003: Experimental Mode B packaging

Optional **framebuffer-replace** artifacts for [repo.wawona.io](https://repo.wawona.io)
and GitHub Releases on [Wawona/framebuffer-replace](https://github.com/Wawona/framebuffer-replace).

**Not** Wawona App Store / TestFlight / Play / ordinary GitHub `Wawona-{calver}-*`
store-safe releases. Operators must **opt in** to experimental direct-display
components. Nothing here upgrades Mode A users automatically.

## Distribution firewall

| Channel | May ship framebuffer-replace? | Must not |
|---------|--------------------------------|----------|
| Wawona Mode A (ASC / Play IPA-AAB) | **No** | Any `fb-*` / IOMFB / baremetal link |
| Wawona `Ship: beta` (stores) | **No** | Same |
| Wawona GitHub Release DMG/IPA (Mode A names) | **No** | Bundled inside `Wawona.app` |
| repo.wawona.io Sileo APT + TrollStore tipa (Mode B lane) | **Yes** (when gated) | wasm / Termux / mixed search |
| framebuffer-replace GitHub Releases | **Yes** (macOS + source bundles) | WindowServer automation tools |
| Wawona Ports catalog debs | **No** unless a port is explicitly scoped | Renamed Wawona product |

Mode B **Wawona application** packages (`Wawona-{calver}-iOS-arm64-rootless.deb`,
TrollStore `Wawona-*.tipa`, macOS desktop-host) remain separate products.
framebuffer-replace ships as **libraries, headers, and lab CLIs** with distinct
package ids and bundle ids.

## Packaging profiles

### P1: macOS experimental (source + static artifacts)

| Field | Value |
|-------|--------|
| **Audience** | Developers integrating direct-display backend behind `fb-contract` |
| **Channel** | GitHub Release on `Wawona/framebuffer-replace` only (not Wawona org app release) |
| **Basename** | `FramebufferReplace-{version}-macOS-{arch}.tar.gz` |
| **Arch** | `arm64` (Apple Silicon). `x86_64` only if a build exists and is tested |
| **Contents** | `libfb_contract.a`, `fb_contract` rmeta/docs, `RELEASE-MANIFEST.json`, `LICENSE`, `RECOVERY.md` |
| **Future** | `fb-probe-macos` CLI (offscreen SymRez capability inspect only) |
| **OS builds** | Document **tested** macOS versions per row in `compatibility-matrix.toml`. Do not claim 25F80 SPI on other builds without a new row |
| **Capabilities** | `Profile::ModeBMacosDirect`. No `dylib` inject, no `framebufferd`, no watchdog/windowserver tooling in tarball |
| **Requires** | Operator reads `experimental: true`. Full panel path may need SIP off + desktop-host policy (Wawona docs); **this package does not perform takeover** |

### P2: iOS TrollStore `.tipa` (lab / diagnostic only)

| Field | Value |
|-------|--------|
| **Audience** | TrollStore sideload lab on supported devices |
| **Channel** | repo.wawona.io human download and/or GitHub Release attachment. **Not** Ship: beta |
| **Basename** | `FramebufferReplace-{version}-iOS-arm64.tipa` |
| **Bundle id** | `com.aspauldingcode.framebuffer-replace.lab` (distinct from Wawona product ids) |
| **Signing** | `ldid -Sents` on binary only; no `_CodeSignature` in tipa |
| **Entitlements** | JIT/IOMFB lab ents only where required for linked iomfb-rs probe; document in manifest `required_capabilities` |
| **Depends** | Pin [iomfb-rs](https://github.com/Wawona/iomfb-rs) at recorded git SHA (not vendored). TrollStore **userspace** channel unless manifest says jailbreak |
| **Limitations** | Install ≠ physical display ownership. SpringBoard may composite. See iomfb-rs `docs/CHANNELS.md` |

### P3: Sileo rootless `.deb`

| Field | Value |
|-------|--------|
| **Scheme** | `rootless` |
| **dpkg Architecture** | `iphoneos-arm64` |
| **Prefix** | `/var/jb` |
| **Package id** | `io.wawona.framebuffer-replace` |
| **Control** | `Tag: role::developer` plus `Tag: experimental::framebuffer-replace` when index supports custom tags |
| **Filename** | `FramebufferReplace_{version}_iphoneos-arm64.deb` |
| **GitHub mirror name** | `FramebufferReplace-{calver}-iOS-arm64-rootless.deb` per Wawona deb naming convention |
| **Contents** | `/var/jb/usr/lib/libfb_contract.a`, headers, optional probe binary under `/var/jb/usr/bin/` |
| **Never** | ElleKit dependency, SpringBoard tweak hooks, exploit binaries |

### P4: Sileo rootful `.deb`

Same as P3 with `iphoneos-arm`, install prefix `/`, scheme `rootful`,
filename `FramebufferReplace_{version}_iphoneos-arm.deb`,
GitHub name `FramebufferReplace-{calver}-iOS-arm64-rootful.deb`.

### P5: RootHide `.deb` (optional)

Only after explicit RootHide test row exists in `compatibility-matrix.toml`:

- `iphoneos-arm64e`, `RootHide: true`, `Tag: role::tweak, roothide::compatible`
- Paths resolved via `jbroot()` in any native helper (see repo.wawona.io packaging guide)

## Release metadata

Every published artifact ships beside (or inside) a **`RELEASE-MANIFEST.json`**
matching `docs/release-manifest.schema.json`. See
`docs/release-manifest.example.json` for a filled template.

Required fields: project version, git commit, platform, architecture, supported
OS builds, deployment profile, required capabilities, experimental flag, SHA-256,
source provenance, license, known limitations pointer, recovery doc pointer.

## Compatibility evidence

Per-profile status lives in `docs/compatibility-matrix.toml`. Each gate is
independent. **Do not** publish a single percentage score.

## Release gates (summary)

Full checklist: `docs/RELEASE-GATES.md`. Publication requires explicit human
approval after all blocking gates pass. CI must not upload to repo.wawona.io or
GitHub Releases without that approval.

## Recovery

Operator recovery steps: `docs/RECOVERY.md`. Every artifact manifest must cite
this file (path or URL) in `recovery_documentation`.

## repo.wawona.io integration (prepared, not live)

Draft index rows and maintainer notes: `docs/catalog/repo-wawona-io-prepared.md`.

**Publication status (2026-12-12):** no `Packages` stanza, no tipa on host, no
framebuffer-replace GitHub Release assets. Preparation only.

## Related repositories

| Repo | Role in packages |
|------|------------------|
| `iomfb-rs` @ pinned SHA | iOS present backend dependency for P2/P3/P4 when enabled |
| `iLand` | **Not** bundled. macOS baremetal remains Wawona desktop-host until cutover |
| `Wawona` | Optional consumer via explicit link; Mode A builds must not depend on fb packages |