# Recovery (experimental artifacts)

Use these steps when a lab install misbehaves. They **do not** guarantee panel
state on every device.

## All profiles

1. Stop the consumer app or daemon that called `DisplaySession::activate`.
2. Call `stop()` on the session (or quit the process) so owner and authorization
   clear per `fb-contract`.
3. Remove the experimental package or tipa if behavior persists.
4. Reboot the device if the display stack was left in an unknown state (iOS) or
   if macOS window server was manually altered outside this project's scope.

## iOS TrollStore tipa (`FramebufferReplace-*.tipa`)

1. Force quit the lab app from the app switcher.
2. TrollStore: uninstall `com.aspauldingcode.framebuffer-replace.lab` (or the
   bundle id named in the release manifest).
3. If JIT was enabled for the lab app, no special disable is required after
   uninstall; do not attach debuggers to system services.
4. Reinstall only from a manifest whose checksum you verified.

## iOS Sileo deb (`FramebufferReplace`)

```text
apt remove io.wawona.framebuffer-replace
# or: dpkg -r io.wawona.framebuffer-replace
apt autoremove
```

If a dependent Wawona Mode B package was installed separately, removing
**io.wawona.framebuffer-replace** must not remove the main Wawona app unless you explicitly
remove that package too.

## macOS experimental tarball

1. Delete extracted files from the install location you chose.
2. If you linked `libfb_contract.a` into another binary, rebuild that consumer
   without the library.
3. If **Wawona desktop-host** Classic session was engaged separately (not by this
   tarball), follow Wawona Mode B recovery in product docs (restore WindowServer,
   do not kick `watchdogd` per `wawona-mode-b-watchdog-safety`).

## Evidence after recovery

File a matrix update: set `recovery_verified` for the profile row when these
steps are exercised on a test device. Do not mark verified without a dated note
in the release ticket.