# Fynix — Windows launcher prototype

![Fynix logo](assets/brand/icon.svg)

**Find anything. Instantly.**

Formerly QuickFind. See the [brand guidelines](docs/BRAND.md) and [design tokens](assets/brand/tokens.json). Compact, Listary-inspired search popup written in Rust with GPUI and gpui-component. No WebView, no Everything, no network requests or external service in this prototype.

**Status:** Source-only v0.1 prototype. The authoring environment has no Rust compiler, internet access for dependency downloads, or Windows desktop; this source has not been compiled or executed. It is not a verified Windows binary. Windows CI is supplied but has not run. The first milestone is a successful build and desktop smoke test.

## Build (Windows 11 x64)

Use native Windows PowerShell (not WSL) and install Rust stable MSVC via https://rustup.rs/ plus Visual Studio 2022 Build Tools with Desktop development with C++ and a Windows SDK. GPU driver and shader-tool prerequisites may apply; consult GPUI's Windows build documentation if compilation fails.

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo test -p quickfind-core
cargo build --release -p quickfind-prototype
.\target\release\quickfind-prototype.exe
```

Or `powershell -ExecutionPolicy Bypass -File .\build.ps1` (only for this script; inspect it first). A Cargo.lock is intentionally not fabricated: commit the generated lockfile after the first successful build. Direct GPUI versions are pinned to the documented compatible pair 0.2.2 / 0.5.1.

Default roots: Desktop, Documents, Downloads, Pictures, Projects, source, OneDrive under USERPROFILE, if present; plus Start Menu shortcuts under APPDATA and PROGRAMDATA. To search your own folders:

```powershell
.\target\release\quickfind-prototype.exe --root 'D:\Projects' --root 'C:\Users\YourName\Documents'
```

Custom roots replace the default file roots, not the Start Menu roots. Use absolute paths. No administrator rights required. Reparse points (including some OneDrive placeholders/junctions) are skipped. Cache/build folders are excluded. The index is capped at 250,000 entries, stored in memory and rebuilt by Refresh. No full-drive MFT index, filesystem watcher, persistent cache, or content index yet.

## Controls

- Type a filename or app name; prefix and subsequence fuzzy matches are ranked.
- `ext:pdf`, `app: terminal`, `dir: projects`, `file: notes` filter the search.
- Up/Down selects; Enter or click opens with Windows ShellExecuteW. Escape minimizes. Double-tap Ctrl restores the window using a non-blocking Windows low-level keyboard hook. If foreground activation is refused by Windows, use the taskbar. Quit exits the process. Refresh rebuilds the index. Light/Dark changes theme.
- Hotkey hook records only the Ctrl tap timing/state and whether another key interrupted it, never key history or text. It forwards every event; no hooks into other processes, no injected input.
- No web search yet. Local names and queries stay local.

## Architecture

- `core/src/lib.rs`: filesystem index, top-K ranking, query filters, pure Ctrl gesture state machine, four unit tests.
- `src/worker.rs`: background scan and search, coalesced requests and generation IDs. No UI-thread filesystem scan.
- `src/main.rs`: GPUI input, compact 8-result list, status, theme and actions.
- `src/native.rs`: isolated Win32 shell and hotkey functions.
- `.github/workflows/windows.yml`: Windows build and core test workflow; produces exe artifact if successful.

## Smoke test checklist (not run)

1. Launch as standard user. Search Start Menu shortcut, PDF, folder and Vietnamese filename. Confirm no stale result opens after typing.
2. Test arrow keys, Enter, mouse click, Escape, Double Ctrl, Ctrl+C/V, holding Ctrl, focus on a second monitor and Vietnamese IME. Verify key combinations still reach the focused application.
3. Create/delete/rename a file, click Refresh, then query again. Remove a file between search and open; verify error message.
4. Test light and dark, 100/150/200% DPI, keyboard layout and foreground restrictions. Check empty state, long paths and startup with inaccessible roots.
5. Measure process private bytes/working set, GPU memory, CPU idle, warm query p50/p95 with fixed 10k/100k/250k corpus. No performance claims before measurement.

## Next milestones

P0: Compile/smoke test, native focus and IME, hotkey cleanup and single-instance/tray, improved virtualized result list, per-user settings. P1: Independent MFT/USN engine (separate least-privilege indexer, ACL-aware results, safe journal restart/resync); full disk search and persistent index. P2: Explorer context search and Open/Save quick switch via Windows shell/UI automation, no arbitrary keystroke interception. P3: opt-in WSL and AI web providers Exa/Tavily/Brave/Parallel with BYOK, explicit network intent, cancellation, secret storage, citations, no local-path leakage. P4: CLI/MCP. No simulated functionality or empty provider modules masquerading as implementation.

References: https://docs.rs/gpui/0.2.2/gpui/ and https://docs.rs/gpui-component/0.5.1/gpui_component/ .
