# Release gates

- [ ] Green Windows CI including the real shortcut launch test, and actual Windows smoke test (Vietnamese IME, DPI, hotkey, theme, WSL and watcher).
- [ ] Benchmark default/fixed-drive scanning and query p95/memory. Watcher patches leaf changes and reconciles uncertain events.
- [ ] Validate opt-in binary cache, stale path filtering, per-user ACLs and atomic replacement on Windows; benchmark incremental leaf updates.
- [ ] MFT/USN indexer: volume identity, journal gaps, rename/delete, hardlinks, ACL-aware results, standard-user UI.
  - On the test system, an unelevated process could not open `C:` for raw reads (Win32 error 5). Both USN query and MFT enumeration worked with an elevated read handle. Do not elevate the launcher or expose raw index paths to the desktop process without permission checks.
- [ ] Validate optional Explorer context menu; implement Explorer type-to-search, Quick Switch and supported dialog matrix.
- [x] Native Windows unelevated smoke: hidden launch, Unicode folder scope, disk cache toggle, second launch, close-to-tray, tray Open callback, and Quit.
- [ ] Exercise the folder picker, live folder/drive changes, the physical tray menu, and both current-user registration toggles. Verify actual sign-in. Check preview and WSL separately. No MCP server or SDK in scope.
- [ ] Web provider live tests, cancellation, secure secret storage and AI answer synthesis.

Do not label unchecked gates as released. v0.2 CI succeeded; v0.3 needs its own verification.
