# repo.wawona.io integration (prepared, not published)

**Status as of 2026-12-12:** no changes merged to `repo.wawona.io`. This document
is the intended index and catalog shape for owner review.

## Principles

- Host remains **Sileo / jailbreak APT** plus optional **TrollStore tipa** mirrors
  per `repo-wawona-io-channels.mdc`. No wasm rows. No Termux `aarch64` rows.
- **Separate** from Wawona Mode A wasm (`wpm`) and from ordinary Wawona app
  release workflows.
- **Opt-in** package ids. No `Upgrade: Wawona` style triggers for Mode A users.

## Proposed APT package (deb)

When `p3` / `p4` gates reach `package_generated`:

| Field | rootless | rootful |
|-------|----------|---------|
| Package | `io.wawona.framebuffer-replace` | `io.wawona.framebuffer-replace` |
| Version | framebuffer-replace release version | same |
| Architecture | `iphoneos-arm64` | `iphoneos-arm` |
| Section | `Development` | `Development` |
| Depends | TBD (empty or `iomfb-rs` deb if split) | same |
| Description | Experimental direct-display contract library for Wawona Mode B integrators | same |

Catalog recipe location (future):

Packaging tools: `cargo` for the libraries, `tar` for the macOS tarball,
`dpkg-deb` for the Debian packages, `zip` for the TrollStore tipa. No Nix
recipe and no flake input.

Debian package identifier: `io.wawona.framebuffer-replace`.

Search / human UI:

- List under `/search/?channel=deb` with badge **Experimental**.
- Short description must state **not** App Store and **not** a Wawona app upgrade.

## Proposed TrollStore mirror

Host tipa beside deb mirrors (same pattern as Wawona Mode B GitHub assets):

| Artifact | URL pattern (example) |
|----------|------------------------|
| Tipa | `https://repo.wawona.io/debs/FramebufferReplace-{version}-iOS-arm64.tipa` |

Manifest JSON co-located: `FramebufferReplace-{version}-iOS-arm64.tipa.manifest.json`
(same schema as `release-manifest.schema.json`).

## Files to touch when publishing (checklist)

| Path | Change |
|------|--------|
| `framebuffer-replace` `cargo` artifacts + `dpkg-deb` control | Package id `io.wawona.framebuffer-replace`. `package_architecture` is the deb arch. `executable_architecture` is the Mach-O arch |
| `repo.wawona.io/Packages` | Generated stanza. Checksum from `fb-manifest` validator, never a placeholder |
| `repo.wawona.io/search/` metadata | Experimental tag + separate from `Wawona` app card |
| `repo.wawona.io/scripts/check-packages.py` | Ensure naming, arch, maintainer, no wasm bleed |

## macOS artifacts

**Not** served from repo.wawona.io APT (no macOS deb in this host's mission).
macOS experimental tarballs use **framebuffer-replace GitHub Releases** only.
repo.wawona.io may link to them from documentation with a clear external label.

## Wawona Ports

Do not add framebuffer-replace to `catalog/deb/gui/*` port flakes. It is not
weston/niri/foot. Keeps Ports native application packages separate.

## Retirement alignment

Do not reintroduce wasm catalog infrastructure or Linux compatibility bundles
for this component.