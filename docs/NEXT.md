# Release gates

- [ ] Green Windows CI and actual Windows 11 smoke test (including Vietnamese IME, DPI and hotkey).
- [ ] Restore coalesced local search while preserving explicit online requests; benchmark p95 and memory.
- [ ] Persist index with versioning, safe cache ACLs and atomic replacement.
- [ ] MFT/USN indexer: volume identity, journal gaps, rename/delete, hardlinks, ACL-aware result filtering; standard-user UI; fallback scan.
- [ ] Explorer context search and Quick Switch: supported dialog matrix, no global capture of text, preserve user input.
- [ ] Single-instance/tray/startup, settings, preview, WSL, CLI/MCP.
- [ ] Web provider fixture and live integration tests; cancellation, secure key storage and explicit AI answer mode.

Do not label any unchecked gate as released. No EXE is verified until CI succeeds.
