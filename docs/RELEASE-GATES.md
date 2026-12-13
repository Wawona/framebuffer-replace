# Experimental release gates

Automatic upload to [repo.wawona.io](https://repo.wawona.io) or GitHub Releases
is **forbidden** until a human records `release_approval` in
`RELEASE-MANIFEST.json`.

## Blocking gates

| Id | Gate | Method |
|----|------|--------|
| G1 | Source provenance | Manifest `source_provenance.entries` lists every non-MIT third-party dep with exact git SHAs. `iomfb-rs` pinned when iOS backends ship |
| G2 | Artifact integrity | `sha256` and `size_bytes` match published file. Recompute before upload |
| G3 | Package inspection | Deb: `dpkg-deb -I` / extract control. Tipa: no `_CodeSignature`, Payload layout per TrollStore rules. Tarball: file list matches README |
| G4 | Dependency verification | iOS: no ElleKit. macOS tarball: no `framebufferd`, `inputd`, inject helpers. Optional `otool -L` / `nm` on built binaries |
| G5 | Mode A isolation | Wawona Mode A artifact gate (`cargo xtask artifact ios mode-a` / macOS store-safe) on a **fresh tip** shows no `fb_contract`, `_wwn_iomfb_*` from framebuffer-replace. framebuffer-replace is not a Wawona Cargo dependency |
| G6 | Documented limitations | `docs/KNOWN-LIMITATIONS.md` linked from manifest |
| G7 | Documented recovery | `docs/RECOVERY.md` linked; `recovery_verified` row updated when drill completed |
| G8 | Explicit approval | Manifest `release_approval` with ticket id (GitHub issue or internal FRAMEBUFFER-* id) |

## repo.wawona.io-specific

| Id | Gate | Method |
|----|------|--------|
| R1 | Channel firewall | Package appears only under jailbreak APT / Mode B download copy. No wasm index row |
| R2 | check-packages.py | Run on repo.wawona.io tree before merge that touches `Packages` |
| R3 | Separate package id | `FramebufferReplace` ≠ `Wawona` product deb id. No `Replaces:` / `Conflicts:` that hijack Mode A |
| R4 | Architecture honesty | One deb per scheme (rootless / rootful / roothide). `Architecture` matches device |
| R5 | Experimental tags | Control or search metadata marks experimental framebuffer components |

## Wawona CI firewall

- **Ship: beta**, **Ship: GitHub assets** (Wawona product): must not pick up framebuffer-replace artifacts.
- Gate: products / packages workflows for `Wawona/Wawona` must not add framebuffer-replace as mandatory input.

## Post-publish

Update `docs/compatibility-matrix.toml` for the profile that shipped. Set
`publication_status` in matrix meta only when at least one artifact is live on
repo.wawona.io or framebuffer-replace GitHub Releases.