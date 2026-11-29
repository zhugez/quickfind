# QuickFind — Windows launcher prototype

Temporary project name. Compact, Listary-inspired search popup written in Rust with GPUI and gpui-component. No WebView or Everything. Optional web search is explicitly submitted by the user.

**Status:** v0.3 development preview. v0.2 passed Windows CI; this revision requires separate CI and interactive Windows testing. No claim of Listary parity.

## Build (Windows 11 x64)

Use native Windows PowerShell (not WSL) and install Rust stable MSVC via https://rustup.rs/ plus Visual Studio 2022 Build Tools with Desktop development with C++ and a Windows SDK. GPU driver and shader-tool prerequisites may apply; consult GPUI's Windows build documentation if compilation fails.

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo test --workspace --release
cargo build --workspace --release --bins
.\target\release\quickfind-prototype.exe
```

Or `powershell -ExecutionPolicy Bypass -File .\build.ps1` (only for this script; inspect it first). A Cargo.lock is intentionally not fabricated: commit the generated lockfile after the first successful build. Direct GPUI versions are pinned to the documented compatible pair 0.2.2 / 0.5.1.

Default roots: Desktop, Documents, Downloads, Pictures, Projects, source, OneDrive under USERPROFILE, if present; plus Start Menu shortcuts under APPDATA and PROGRAMDATA. To search your own folders:

```powershell
.\target\release\quickfind-prototype.exe --root 'D:\Projects' --root 'C:\Users\YourName\Documents'
```

Custom roots replace the default file roots, not the Start Menu roots. Use absolute paths. No administrator rights required. Reparse points (including some OneDrive placeholders/junctions) are skipped. Cache/build folders are excluded. The default index is capped at 250,000 entries. Opt in to `--all-drives` for accessible fixed-drive traversal capped at 2 million entries (not MFT). `--wsl Ubuntu` attempts to index the distribution home via UNC and may start the distribution. File change notifications patch ordinary file changes and trigger debounced full rescans for uncertain events; periodic rescans provide fallback for roots that cannot be watched. Optional persistent snapshots use `--cache`; no content index yet. Whole-drive traversal increases scan time and peak memory.

## Controls

- Type a filename or app name; prefix and subsequence fuzzy matches are ranked.
- `ext:pdf`, `app: terminal`, `dir: projects`, `file: notes` filter the search.
- Up/Down selects; Enter or click opens with Windows ShellExecuteW. Escape minimizes. Double-tap Ctrl restores the window using a non-blocking Windows low-level keyboard hook. If foreground activation is refused by Windows, use the taskbar. Quit exits the process. Refresh rebuilds the index. The appearance button opens all four Catppuccin flavors (Latte, Frappé, Macchiato, Mocha). Mocha and Blue are default. All 14 Catppuccin accents are selectable for every flavor (56 combinations). Accent is stored separately in `accent.txt`. Flavor selection persists in `%LOCALAPPDATA%\QuickFind\appearance.txt`.
- Hotkey hook records only the Ctrl tap timing/state and whether another key interrupted it, never key history or text. It forwards every event; no hooks into other processes, no injected input.
- Copy copies the selected path/URL; Reveal selects a local item in Explorer.
- `path:projects ext:rs` filters paths. Local queries stay local.
- Optional web search: set `EXA_API_KEY`, `TAVILY_API_KEY`, `BRAVE_API_KEY`, or `PARALLEL_API_KEY` in the launching process environment (never commit secrets). Type `exa: rust`, `tavily: rust`, `brave: rust`, or `parallel: rust`, then press Enter to send that query to the named provider. The next Enter opens the selected HTTP(S) link. Each request may incur provider charges. No AI-generated answer, persistent key storage or live API validation yet. The web worker is bounded and time-limited; stale replies are ignored by generation.

## CLI

`quickfind-cli.exe --root D:\Projects --json ext:rs pingloom` returns local search results as JSON. The CLI is a separate workspace crate (`cargo build -p quickfind-cli --release`), without desktop or HTTP dependencies. CLI builds its own index per invocation; it does not share the desktop index. `--limit`, `--all-drives`, and `--wsl` are supported. A second desktop launcher instance exits without activating the first.

## Explorer context menu (optional)

From native PowerShell, run `./scripts/windows-integration.ps1 -Action Install -ExePath 'C:\path\quickfind-prototype.exe'` to register **Search with QuickFind** for directories and folder backgrounds for your account. Add `-Startup` only if you want the normal launcher to open at sign-in. `-Action Uninstall` removes both registrations. No admin required. Context mode opens a separate folder-scoped search, avoids the global hotkey and exits after opening a result or pressing Escape. It does not yet implement Explorer type-to-search or Open/Save Quick Switch. Interactive testing required.

## Architecture

- `core/src/lib.rs`: filesystem index, top-K ranking, query filters, pure Ctrl gesture state machine, four unit tests.
- `src/worker.rs`: background scan and search, coalesced local requests, generation IDs and bounded dedicated web worker. No UI-thread filesystem scan.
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

P0: Compile/smoke test, native focus and IME, hotkey cleanup and single-instance/tray, improved virtualized result list, per-user settings. P1: Independent MFT/USN engine (separate least-privilege indexer, ACL-aware results, safe journal restart/resync); full disk search and persistent index. P2: Explorer context search and Open/Save quick switch via Windows shell/UI automation, no arbitrary keystroke interception. P3: opt-in WSL, improve the four web providers with cancellation, Credential Manager, snippets, answer synthesis and live integration tests. P4: Desktop and standalone CLI polish. MCP is explicitly out of scope. No simulated functionality or empty provider modules masquerading as implementation.

References: https://docs.rs/gpui/0.2.2/gpui/ and https://docs.rs/gpui-component/0.5.1/gpui_component/ .

## Incremental updates and preview (development)

Ordinary leaf create/delete/rename events patch the in-memory index; uncertain events, directory moves and overflow trigger a full background reconciliation. `--cache` opts in to a per-user binary snapshot at `%LOCALAPPDATA%/QuickFind/index-v1.bin`; startup validates cached hits and immediately reconciles. Snapshots are written after complete scans, not every incremental edit. Delete the snapshot to clear it. The cache contains file paths, so avoid enabling it on shared or sensitive machines. Preview explicitly reads up to 4 KiB of supported plain text files or metadata; no active content. These features require Windows CI and runtime validation.

## Opening items / diagnostics

Enter, clicking a search result, or the Open button dispatches the selected target to a separate COM-initialized Windows shell thread. Windows registered file associations and shortcuts are used; the launcher only minimizes after the shell accepts the request. Errors remain visible. Paste an absolute path and press Enter to open it directly, even before indexing finishes. `quickfind-prototype.exe --open "C:\\path\\file.txt"` provides a diagnostic exit status (0 accepted, 1 rejected). CI runs a controlled `.lnk` that writes a marker and checks missing-target rejection. Interactive GPUI keyboard/mouse and normal file associations still require desktop smoke tests.
