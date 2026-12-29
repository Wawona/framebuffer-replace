# Wawona shared framebuffer dependency source port

Base public development: `5ae418aafcb011153f3fdefa19e8cc741f1918b7`.
Source-only port from the local committed development tree
`6643b84073c175f4d3688a3616ae4f5fcd4eb480`.
The seven changed code files are byte-for-byte from that immutable tree.

Relevant original commits (in order):
- `386b45f` and `e27e271` retain honest display submission/restore capability declarations.
- `9f9a774` introduces the test output handoff; `652ce7d` carries actual composed pixels.
- `d3c2b98` introduces the IOSurface bounce source (derived from iLand revision
  `fb5e04a94824e60b4fd1a0e6738bf9cc1f30136c`, historical
  `dependencies/libs/iland/upstream/shims/drm/framebufferd`).
  The port only maintains IOSurface resource behavior; it does not call
  `presentSurface`, control WindowServer, install rootless packages, or claim native scanout.
- `4a1e2bc` introduces the rotating IOSurface pool and synthetic HID map;
  `0785cd7` ties completion to ownership generations;
  `6643b84` rejects stale GPU stores without counting copies.

No prior commit history is rewritten or claimed to be already public. The
source-only port deliberately excludes unrelated iOS probe changes, binary
packages, preservation bundles, historical daemon source copies, and local
uncommitted work. Existing repository MIT license remains unchanged.
Native qualification is distinct from simulation: `TestOutput` rejects
native submission and simulations must not be labeled native completion.

## Native ownership and boundary hardening

A reviewer found the preserved source used unsynchronized global IOSurface
pool state. Default parallel native tests reproduced a real race: one test
shut down another's checked-out slot. The follow-up makes the whole lifetime
exclusive with a non-Send/non-Sync Rust `PoolSession` (including Drop-based
cleanup), not a per-call lock or single-threaded test runner. The raw pointer
bounce entry is unsafe with an explicit retain/lifetime contract, and all
normal native calls are serialized.

Checked dimensions, allocation and actual IOSurface layout/coordinates,
Metal source stride/length, lock return values and stale-generation refusal
are enforced before copying. Allocations are bounded to 256 MiB per BGRA
surface, and native IOSurface byte-row alignment is requested; a valid 2x2
Metal transfer exposed and verified the alignment correction. The native tests
include a second-thread lease admission rejection, invalid dimensions,
truncated/invalid source stride, invalid pixel access, stale ownership and
compile-fail Send/Sync checks. The source-only parent remains immutable.
