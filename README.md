# Fynix

![Fynix logo](assets/brand/icon.svg)

**Find anything. Instantly.**

Fynix, formerly QuickFind, is a compact Windows launcher built with Rust and GPUI. It searches file names and Start Menu shortcuts locally. Web queries go to a provider only when you submit them explicitly. See the [brand guidelines](docs/BRAND.md) and [design tokens](assets/brand/tokens.json).

**Status:** v0.3 development preview. The Windows x64 build, shortcut tests, and basic desktop search passed locally. This revision still needs GitHub CI and the full manual checklist.

## Run on Windows 11 x64

1. Open a successful **Windows build** run in this repository's Actions tab.
2. Download and extract the `fynix-windows` artifact.
3. Double-click `Fynix.exe`. No terminal or CLI is required.

If Windows reports that `VCRUNTIME140.dll` is missing, install the Microsoft Visual C++ Redistributable for x64.

Fynix searches your Desktop, Documents, Downloads, Pictures, Projects, source and OneDrive folders when present under your user profile. It also searches Start Menu shortcuts. Type a name to expand the bar and show results. Press Enter to open the selected result. Clear the query to return to the compact bar. Use **Settings** to change appearance, refresh the index, or quit.

## Build from source

Install Rust stable for Windows MSVC and Visual Studio Build Tools with **Desktop development with C++**. Install the Windows SDK with `fxc.exe` for the release build.

Run `./build.ps1` in PowerShell on Windows. The script runs tests, builds the executable, and checks that Windows can open a shortcut. The executable is at `target/release/Fynix.exe`.

### Optional search scope for developers

To override the default folders when testing the desktop app:

```powershell
.\target\release\Fynix.exe --root 'D:\Projects' --root 'C:\Users\YourName\Documents'
```

Custom roots replace the default file roots, not the Start Menu roots. Use absolute paths. No administrator rights required. Reparse points (including some OneDrive placeholders/junctions) are skipped. Cache/build folders are excluded. The default index is capped at 250,000 entries. Opt in to `--all-drives` for accessible fixed-drive traversal capped at 2 million entries (not MFT). `--wsl Ubuntu` attempts to index the distribution home via UNC and may start the distribution. File change notifications patch ordinary file changes and trigger debounced full rescans for uncertain events; periodic rescans provide fallback for roots that cannot be watched. Optional persistent snapshots use `--cache`; no content index yet. Whole-drive traversal increases scan time and peak memory.

## Controls

- Type a filename or app name; prefix and subsequence fuzzy matches are ranked.
- `ext:pdf`, `app: terminal`, `dir: projects`, `file: notes` filter the search.
- Up/Down selects; Enter or click opens with the Windows shell. Escape minimizes. Double-tap Ctrl restores the window using a non-blocking Windows low-level keyboard hook. If foreground activation is refused by Windows, use the taskbar. Quit exits the process. Refresh rebuilds the index. The appearance button opens all four Catppuccin flavors (Latte, Frappé, Macchiato, Mocha). Mocha and Mauve are the defaults. All 14 Catppuccin accents are selectable for every flavor (56 combinations). Accent is stored separately in `accent.txt`. Flavor selection persists in `%LOCALAPPDATA%\QuickFind\appearance.txt`.
- Hotkey hook records only the Ctrl tap timing/state and whether another key interrupted it, never key history or text. It forwards every event; no hooks into other processes, no injected input.
- Copy copies the selected path/URL; Reveal selects a local item in Explorer.
- `path:projects ext:rs` filters paths. Local queries stay local.
- Optional web search: set `EXA_API_KEY`, `TAVILY_API_KEY`, `BRAVE_API_KEY`, or `PARALLEL_API_KEY` in the launching process environment (never commit secrets). Type `exa: rust`, `tavily: rust`, `brave: rust`, or `parallel: rust`, then press Enter to send that query to the named provider. The next Enter opens the selected HTTP(S) link. Each request may incur provider charges. No AI-generated answer, persistent key storage or live API validation yet. The web worker is bounded and time-limited; stale replies are ignored by generation.

## Desktop settings

Open **Settings → Desktop settings**. Changes apply immediately.

- **Add folder…** replaces the default file folders with the folders you choose. Fynix still searches Start Menu shortcuts. Remove all custom folders to return to the default scope.
- **Search all fixed drives** adds accessible folders from fixed drives. Fynix scans folders with your Windows permissions. It does not read the NTFS Master File Table.
- **Keep an index cache on disk** opts in to storing file paths on disk. Turning it off stops Fynix from reading and updating the cache. It does not delete an existing cache.
- **Hide to tray when dismissed** keeps Fynix running without a taskbar window. Use the Fynix tray icon or double-tap Ctrl to reopen it. To stop Fynix, right-click its tray icon and select **Quit Fynix**.
- **Start at sign-in** starts Fynix in the background for your Windows account.
- **Explorer context menu** adds **Search with Fynix** for folders and folder backgrounds. On Windows 11, use **Show more options** if necessary.

If you move `Fynix.exe`, disable and re-enable the sign-in and Explorer settings to update their paths.

The Explorer menu opens a separate search for that folder. Press Escape or open a result to close that search. Explorer type-to-search and Open/Save Quick Switch are not implemented.

## Architecture

- `core/src/lib.rs`: filesystem index, top-K ranking, query filters, pure Ctrl gesture state machine, four unit tests.
- `src/worker.rs`: background scan and search, coalesced local requests, generation IDs and bounded dedicated web worker. No UI-thread filesystem scan.
- `src/main.rs`: GPUI input, compact 8-result list, status, theme and actions.
- `src/native.rs`: isolated Win32 shell and hotkey functions.
- `.github/workflows/windows.yml`: Builds and tests the Windows desktop app, then uploads the GUI executable.

## Manual desktop test checklist

On an unlocked Windows desktop, run `./scripts/test-compact.ps1` in PowerShell 7.4 or later to check that the launcher grows and shrinks without moving.

1. Launch as standard user. Search Start Menu shortcut, PDF, folder and Vietnamese filename. Confirm no stale result opens after typing.
2. Test arrow keys, Enter, mouse click, Escape, Double Ctrl, Ctrl+C/V, holding Ctrl, focus on a second monitor and Vietnamese IME. Verify key combinations still reach the focused application.
3. Create/delete/rename a file, click Refresh, then query again. Remove a file between search and open; verify error message.
4. Test light and dark, 100/150/200% DPI, keyboard layout and foreground restrictions. Check empty state, long paths and startup with inaccessible roots.
5. Measure process private bytes/working set, GPU memory, CPU idle, warm query p50/p95 with fixed 10k/100k/250k corpus. No performance claims before measurement.

## Next milestones

Remaining Windows work includes native IME verification, an NTFS MFT/USN indexer with permission checks, Explorer type-to-search, and Open/Save Quick Switch. P3: opt-in WSL, improve the four web providers with cancellation, Credential Manager, snippets, answer synthesis and live integration tests. A standalone CLI and MCP are outside the Windows desktop release scope. No simulated functionality or empty provider modules masquerading as implementation.

References: https://docs.rs/gpui/0.2.2/gpui/ and https://docs.rs/gpui-component/0.5.1/gpui_component/ .

## Incremental updates and preview (development)

Ordinary leaf create/delete/rename events patch the in-memory index; uncertain events, directory moves and overflow trigger a full background reconciliation. The disk cache setting opts in to a per-user binary snapshot at `%LOCALAPPDATA%/QuickFind/index-v1.bin`; startup validates cached hits and immediately reconciles. Snapshots are written after complete scans, not every incremental edit. Delete the snapshot to clear it. The cache contains file paths, so avoid enabling it on shared or sensitive machines. Preview explicitly reads up to 4 KiB of supported plain text files or metadata; no active content. These features require Windows CI and runtime validation.

## Opening items / diagnostics

Enter, clicking a search result, or the Open button dispatches the selected target to a separate COM-initialized Windows shell thread. Windows registered file associations and shortcuts are used; the launcher only minimizes after the shell accepts the request. Errors remain visible. Paste an absolute path and press Enter to open it directly, even before indexing finishes. `Fynix.exe --open "C:\\path\\file.txt"` provides a diagnostic exit status (0 accepted, 1 rejected). CI runs a controlled `.lnk` that writes a marker and checks missing-target rejection. Interactive GPUI keyboard/mouse and normal file associations still require desktop smoke tests.
