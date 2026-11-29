# Release gates

- [ ] Green v0.3 Windows CI and actual Windows smoke test (Vietnamese IME, DPI, hotkey, theme, WSL and watcher).
- [ ] Benchmark default/fixed-drive scanning and query p95/memory. Watcher uses debounced full rescans, not incremental changes.
- [ ] Validate opt-in binary cache, stale path filtering, per-user ACLs and atomic replacement on Windows; benchmark incremental leaf updates.
- [ ] MFT/USN indexer: volume identity, journal gaps, rename/delete, hardlinks, ACL-aware results, standard-user UI.
- [ ] Explorer context search, Quick Switch and supported dialog matrix.
- [ ] Tray/startup, preview, WSL runtime validation, MCP/extension SDK.
- [ ] Web provider live tests, cancellation, secure secret storage and AI answer synthesis.

Do not label unchecked gates as released. v0.2 CI succeeded; v0.3 needs its own verification.
