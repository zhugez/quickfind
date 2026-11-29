$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test --locked --release -p quickfind-prototype -p quickfind-core
if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
cargo build --locked --release -p quickfind-prototype
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
& .\scripts\test-launch.ps1
Write-Host 'Executable: target\release\Fynix.exe'
