$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test -p quickfind-core
if ($LASTEXITCODE -ne 0) { throw 'Core tests failed' }
cargo build --release -p quickfind-prototype
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
Write-Host 'Executable: target\release\quickfind-prototype.exe'
