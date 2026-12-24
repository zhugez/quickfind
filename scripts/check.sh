#!/usr/bin/env bash
# Checks from Linux or WSL: core tests and repo rules, then the Windows app tests.
# With WSL interop the Windows test executable also runs. Elsewhere it is only compiled.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test --locked -p quickfind-core
cargo check --locked -p quickfind-cli
out=$(cargo test --locked --target x86_64-pc-windows-gnu -p quickfind-prototype --no-run 2>&1) || { echo "$out"; exit 1; }
exe=$(sed -n 's/.*Executable unittests src\/main.rs (\(.*\))/\1/p' <<<"$out")
[ -f "$exe" ] || { echo "$out"; echo 'No test executable found.'; exit 1; }
if ! command -v cmd.exe >/dev/null; then echo "Compiled only: $exe"; exit 0; fi
# GPUI imports Common Controls v6. Test executables have no manifest, so supply one.
# Windows ignores a side-by-side manifest on a WSL path, so run a copy from Windows temp.
tmp=$(mktemp -d "$(wslpath "$(cd /mnt/c && cmd.exe /d /c 'echo %TEMP%' | tr -d '\r')")/fynix-check.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
x86_64-w64-mingw32-strip -o "$tmp/tests.exe" "$exe"
cat >"$tmp/tests.exe.manifest" <<'XML'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="amd64" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency></assembly>
XML
chmod +x "$tmp/tests.exe"
"$tmp/tests.exe" --test-threads=1
