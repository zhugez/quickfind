# Fynix

![Fynix logo](assets/brand/icon.svg)

**Find anything. Instantly.**

Fynix, formerly QuickFind, is a compact Windows launcher built with Rust and GPUI. It searches file names and Start Menu shortcuts locally. Web queries go to a provider only when you submit them.

**Status:** v0.4 development preview.

## Run on Windows 11 x64

1. Open a successful **Windows build** run in this repository's Actions tab.
2. Download and extract the `fynix-windows` artifact.
3. Double-click `Fynix.exe`.

If Windows reports that `VCRUNTIME140.dll` is missing, install the Microsoft Visual C++ Redistributable for x64.

## Search

Fynix searches your usual user folders and Start Menu shortcuts. Links and build folders are skipped.

- Type part of a name. Up/Down selects and Enter opens. Escape dismisses.
- Double-tap Ctrl to bring Fynix back.
- Filters: `ext:pdf`, `path:projects`, `app: terminal`, `dir: projects`, `file: notes`.
- Ctrl+K lists actions for the selected result, such as copying its path or opening a terminal. **Open in Editor** needs `FYNIX_EDITOR` set to the full path of an editor `.exe`.
- Paste an absolute path and press Enter to open it directly.
- Web search: set `EXA_API_KEY`, `TAVILY_API_KEY`, `BRAVE_API_KEY` or `PARALLEL_API_KEY` before you start Fynix. Then type `exa: rust`, `tavily: rust`, `brave: rust` or `parallel: rust` and press Enter. The provider may charge for each request.

## Settings

Open **Settings → Desktop settings** to choose folders, search all fixed drives, hide to the tray, start at sign-in or add the Explorer menu.

**Keep an index cache on disk** stores file paths on disk. Leave it off on shared or sensitive machines. Turning it off does not delete an existing cache. To clear it, delete `%LOCALAPPDATA%\QuickFind\index-v1.bin`.

If you move `Fynix.exe`, disable and re-enable the sign-in and Explorer settings to update their paths.

Command line: `--root PATH` replaces the default folders, `--all-drives` searches fixed drives, `--wsl DISTRO` adds a WSL home folder and `--cache` turns on the disk cache.

## Build

Install Rust stable for Windows MSVC, Visual Studio Build Tools with **Desktop development with C++**, and the Windows SDK. Run `./build.ps1`. The executable is `target/release/Fynix.exe`.

On Linux or WSL, run `scripts/check.sh` to test the search core and compile the Windows tests.
