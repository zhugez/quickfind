$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test --workspace --release
if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
cargo build --workspace --release --bins
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
Write-Host 'Executables: target\release\quickfind-prototype.exe and quickfind-cli.exe'
