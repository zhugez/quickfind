# Runs each Ctrl+K executor once against a temporary fixture on an unlocked desktop.
# Sends SendInput keys to Fynix, writes the clipboard (text is restored), and stops only processes started by that Fynix.
param([string]$ExePath = (Join-Path $PSScriptRoot '../target/release/Fynix.exe'), [string]$OutDir = (Get-Location).Path, [string[]]$Only)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $ExePath).Path
$src = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'test-actions.ps1'))
$a = $src.IndexOf("@'") + 3
Add-Type -TypeDefinition $src.Substring($a, $src.IndexOf("'@") - $a)
Add-Type -AssemblyName System.Drawing
$log = Join-Path $OutDir 'executors.log'
Set-Content -LiteralPath $log -Value "start $(Get-Date -Format o) exe=$exe"
function Log($m) { Add-Content -LiteralPath $log -Value "$(Get-Date -Format HH:mm:ss.fff) $m" }

$root = Join-Path ([IO.Path]::GetTempPath()) ('FynixExec-' + [Guid]::NewGuid().ToString('N'))
$folder = Join-Path $root 'fixtures Tổng hợp & 100%'
$file = Join-Path $folder 'fynix-action-fixture.txt'
$tools = Join-Path $root 'tools'
$marker = Join-Path $root 'pi-marker.txt'
New-Item -ItemType Directory -Path $folder, $tools | Out-Null
Set-Content -LiteralPath $file -Value 'fixture'
Set-Content -LiteralPath (Join-Path $tools 'fynixpi.cmd') -Encoding ascii -Value @('@echo off', 'chcp 65001 >nul', 'cd > "%FYNIX_TEST_MARKER%"')
$savedClipboard = Get-Clipboard -Raw
$script:passed = 0; $script:failed = 0

function Height($h) { $r = [FynixActionSmoke]::Bounds($h); $r.Bottom - $r.Top }
function Wait-Height($h, [scriptblock]$ok) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Milliseconds 50; $x = Height $h; if (& $ok $x) { return $x } } while ($t.Elapsed.TotalSeconds -lt 8)
    throw "height wait timed out at $x"
}
function Shot($h, $name) {
    $r = [FynixActionSmoke]::Bounds($h)
    $b = New-Object Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
    $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $b.Size)
    $b.Save((Join-Path $OutDir "exec-$name.png")); $g.Dispose(); $b.Dispose()
}
function Tree($rootId) {
    $all = @(Get-CimInstance Win32_Process); $ids = [Collections.Generic.List[uint32]]::new(); $ids.Add($rootId); $found = @()
    for ($i = 0; $i -lt $ids.Count; $i++) {
        foreach ($p in $all | Where-Object { $_.ParentProcessId -eq $ids[$i] -and $_.CreationDate -ge $script:caseStart }) { $found += $p; $ids.Add($p.ProcessId) }
    }
    $found
}
function RevealWindows {
    @((New-Object -ComObject Shell.Application).Windows() | Where-Object { try { $_.Document.Folder.Self.Path -eq $folder } catch { $false } })
}
function Assert($cond, $msg) { if (-not $cond) { throw $msg } }

function Run-Case($name, [int]$downs, [hashtable]$extra, [scriptblock]$check) {
    if ($Only -and $name -notin $Only) { return }
    $script:caseStart = (Get-Date).AddSeconds(-1)
    $envs = @{ LOCALAPPDATA = (Join-Path $root "local-$name"); FYNIX_EDITOR = $null; FYNIX_PI_AGENT = $null }
    foreach ($k in $extra.Keys) { $envs[$k] = $extra[$k] }
    $p = Start-Process -FilePath $exe -ArgumentList @('--context', '--root', ('"{0}"' -f $folder)) -PassThru -Environment $envs
    $spawned = @()
    try {
        $t = [Diagnostics.Stopwatch]::StartNew()
        do { Start-Sleep -Milliseconds 100; $p.Refresh(); if ($p.HasExited) { throw 'Fynix exited early' } } while ($p.MainWindowHandle -eq 0 -and $t.Elapsed.TotalSeconds -lt 12)
        $h = $p.MainWindowHandle; Start-Sleep -Milliseconds 700
        $bar = Height $h
        [FynixActionSmoke]::Text($h, 'file: fynix-action-fixture')
        $null = Wait-Height $h { param($x) $x -gt $bar }; Start-Sleep -Milliseconds 300
        $res = Height $h
        [FynixActionSmoke]::CtrlK($h)
        $null = Wait-Height $h { param($x) $x -gt ($res + 100) }
        for ($i = 0; $i -lt $downs; $i++) { [FynixActionSmoke]::InputKey($h, 0x28); Start-Sleep -Milliseconds 120 }
        Shot $h "$name-selected"
        [FynixActionSmoke]::InputKey($h, 0x0D)
        Start-Sleep -Seconds 2
        $p.Refresh()
        $spawned = @(Tree $p.Id)
        Log "$name spawned: $(($spawned | ForEach-Object { '{0}#{1} [{2}]' -f $_.Name, $_.ProcessId, $_.CommandLine }) -join ' | ')"
        if (-not $p.HasExited) { Start-Sleep -Milliseconds 300; Shot $h "$name-after" }
        & $check $p $spawned
        Log "$name PASS"; $script:passed++
    } catch { Log "$name FAIL $($_.Exception.Message)"; $script:failed++ }
    finally {
        foreach ($s in $spawned) { Stop-Process -Id $s.ProcessId -Force -ErrorAction SilentlyContinue }
        if (-not $p.HasExited) { $null = $p.CloseMainWindow(); if (-not $p.WaitForExit(3000)) { $p.Kill() } }
    }
}

try {
    Run-Case 'open' 0 @{} { param($p, $s)
        Assert $p.HasExited 'Fynix context window did not close after Open'
        Assert ($s | Where-Object { $_.CommandLine -like '*fynix-action-fixture.txt*' }) 'no process opened the fixture file' }
    Run-Case 'reveal' 1 @{} { param($p, $s)
        $t = [Diagnostics.Stopwatch]::StartNew(); do { $w = @(RevealWindows); if ($w.Count) { break }; Start-Sleep -Milliseconds 250 } while ($t.Elapsed.TotalSeconds -lt 6)
        Assert $w.Count 'no Explorer window shows the fixture folder'
        $items = $w[0].Document.SelectedItems(); $sel = @(for ($i = 0; $i -lt $items.Count; $i++) { $items.Item($i).Path })
        foreach ($x in $w) { $x.Quit() }
        Assert ($sel -contains $file) "Explorer selection was [$($sel -join ',')]"
        Assert (-not $p.HasExited) 'Fynix exited after Reveal' }
    Run-Case 'copyname' 3 @{} { param($p, $s)
        $c = Get-Clipboard -Raw; Assert ($c -ceq 'fynix-action-fixture.txt') "clipboard was [$c]" }
    Run-Case 'copyparent' 4 @{} { param($p, $s)
        $c = Get-Clipboard -Raw; Assert ($c -ceq $folder) "clipboard was [$c]" }
    Run-Case 'terminal' 5 @{} { param($p, $s)
        Assert ($s | Where-Object { $_.Name -eq 'cmd.exe' -and $_.CommandLine -like '*/d*' }) 'no cmd.exe /d child' }
    Run-Case 'editor' 6 @{ FYNIX_EDITOR = (Join-Path $env:WINDIR 'System32\notepad.exe') } { param($p, $s)
        Assert ($s | Where-Object { $_.CommandLine -like '*fynix-action-fixture.txt*' }) 'editor did not receive the fixture path' }
    Run-Case 'editor-missing' 6 @{} { param($p, $s)
        Assert (-not $p.HasExited) 'Fynix exited'; Assert ($s.Count -eq 0) 'a process was started' }
    Run-Case 'pi' 7 @{ FYNIX_PI_AGENT = 'fynixpi'; PATH = "$tools;$env:PATH"; FYNIX_TEST_MARKER = $marker } { param($p, $s)
        $t = [Diagnostics.Stopwatch]::StartNew(); while (-not (Test-Path -LiteralPath $marker) -and $t.Elapsed.TotalSeconds -lt 8) { Start-Sleep -Milliseconds 250 }
        Assert (Test-Path -LiteralPath $marker) 'pi command did not run'
        $cwd = ([IO.File]::ReadAllText($marker, [Text.Encoding]::UTF8)).Trim()
        Log "pi marker cwd=[$cwd]"
        Assert ($cwd -ceq $folder) "pi working directory was [$cwd]"
        Assert ($s | Where-Object { $_.Name -eq 'powershell.exe' }) 'no Windows PowerShell host' }
    Run-Case 'pi-missing' 7 @{ FYNIX_PI_AGENT = 'fynix-missing-agent' } { param($p, $s)
        Assert (-not $p.HasExited) 'Fynix exited'; Assert ($s.Count -eq 0) 'a process was started' }
} finally {
    if ($null -ne $savedClipboard) { Set-Clipboard -Value $savedClipboard; Log 'clipboard text restored' }
    try { Remove-Item -LiteralPath $root -Recurse -Force; Log 'fixture removed' } catch { Log "fixture cleanup failed: $($_.Exception.Message)" }
    Log "EXEC_COMPLETE passed=$script:passed failed=$script:failed"
}
