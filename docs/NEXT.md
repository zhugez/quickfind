# v0.4 Motion & Actions candidate

The source implementation is present. Release verification remains incomplete. The package version remains 0.3.0.

- [x] Standalone motion primitives: four tests passed on Linux.
- [x] Native Windows MSVC release build passed in the isolated candidate copy.
- [x] Native Windows release tests passed sequentially: application 13/13 and core 9/9.
- [ ] Launcher motion and reduced-motion desktop checks. Reduced motion passed on the desktop: transitions snap with client-area animation off and animate with it on. Hit-testing and DPI changes during motion are not checked. One unelevated desktop smoke passed Ctrl+K expansion and Escape dismissal. It did not establish motion quality or lifecycle behavior.
- [x] Action dispatch checks. All executors passed a SendInput desktop run on 2026-12-04: Open, Reveal, Copy path/filename/parent, Terminal, configured and missing Editor, Pi Agent and missing Pi Agent. History: Fixed: Enter in the open panel opened the result instead of the action. After the fix, a SendInput smoke passed Copy path with a Unicode/&/% fixture path. Other executors are unverified. Earlier notes: A desktop Copy-path attempt changed the shared clipboard but did not match the fixture-file path. The text length matched the context-folder path, but the full text was not retained. The latest attempt stopped before input because Fynix could not obtain foreground focus.
- [x] Intermittent desktop cache-setting failure: the test read settings.json once, right after posting keys. It now polls, and 8/8 runs passed. The race cause is likely but not proven. History: One failure was followed by five passes. The cause remains unknown.
- [ ] Measure startup, query, motion frames, idle CPU/rendering and memory on the same Windows host and immutable corpus against baseline HEAD. A 20-run cold launch/idle/memory comparison found no detected difference. A 10-run posted-message query/motion series kept the top edge fixed and showed interruptible reversal. One candidate run stayed expanded after the query was cleared. A 40-cycle reproduction gave candidate 0/40 and baseline 2/40 unsettled cycles, so the symptom is not specific to v0.4; its root cause is unknown. Idle render counts, presented-frame timing and warm startup are not measured.
- [x] All 56 theme/accent combinations render the expected Catppuccin base and accent colors (PrintWindow pixel check, 2026-12-04).
- [ ] Check native IME, DPI changes, pointer hit-testing during motion, tray, Explorer and web providers. The host has only an en-US keyboard and a fixed 120 DPI.

The action smoke overwrote the shared Windows clipboard. Its previous content was not restored and cannot be recovered from the retained logs. The current revision parsed and its embedded C# interop declarations compiled with PowerShell 7.6.10 through stdin. RECT/INPUT sizes checked as 16/40 bytes. No input or clipboard API was called, and the smoke script has not been executed. Its restoration and pointer-targeting paths remain unverified. Do not run clipboard checks until those paths are reviewed and foreground access is available.

See [VERIFICATION-v0.4.md](VERIFICATION-v0.4.md) for test evidence, limits and the benchmark protocol.

## Inherited release gates

These items are retained from the previous checklist in HEAD. They are not all part of the v0.4 implementation scope. In particular, MFT/USN work remains out of scope.

- [ ] Green Windows CI, including the real shortcut launch test, and actual Windows smoke checks for Vietnamese IME, DPI, hotkey, theme, WSL and watcher behavior.
- [ ] Benchmark default/fixed-drive scanning, query p95 and memory. The watcher patches leaf changes and reconciles uncertain events.
- [ ] Validate the opt-in binary cache, stale-path filtering, per-user ACLs and atomic replacement on Windows. Benchmark incremental leaf updates.
- [ ] MFT/USN indexer: volume identity, journal gaps, rename/delete, hardlinks, ACL-aware results and standard-user UI. On the test system, an unelevated process could not open C: for raw reads (Win32 error 5). USN query and MFT enumeration worked with an elevated read handle. Do not elevate the launcher or expose raw index paths to the desktop process without permission checks.
- [ ] Validate the optional Explorer context menu. Implement Explorer type-to-search, Quick Switch and the supported dialog matrix.
- [x] Historical v0.3 unelevated Windows smoke: hidden launch, Unicode folder scope, disk-cache toggle, second launch, close-to-tray, tray Open callback and Quit. This is not v0.4 candidate evidence.
- [ ] Exercise the folder picker, live folder/drive changes, physical tray menu and both current-user registration toggles. Verify actual sign-in. Check preview and WSL separately. No MCP server or SDK is in scope.
- [ ] Test live web-provider submission and cancellation, secure secret storage and AI answer synthesis.

The previous checklist recorded v0.2 CI as successful. v0.3 still required its own verification. Do not label unchecked gates as released. Do not elevate the launcher. Do not bump the package version before the release gates pass.
