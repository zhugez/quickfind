# Run on an unlocked Windows desktop in PowerShell 7.4+. Quit Fynix first.
param([string]$ExePath = (Join-Path $PSScriptRoot '../target/release/Fynix.exe'))
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $ExePath).Path

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class FynixTestDesktop {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string windowClass, string title);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
}
'@

function Send-LauncherKey([uint32]$key, [int]$scan) {
    $press = ($scan -shl 16) -bor 1
    $release = $press -bor 0xC0000000
    if (-not [FynixTestDesktop]::PostMessage($hwnd, 0x100, [IntPtr]::new($key), [IntPtr]::new($press)) -or
        -not [FynixTestDesktop]::PostMessage($hwnd, 0x101, [IntPtr]::new($key), [IntPtr]::new($release))) {
        throw "Could not send key $key to the test window."
    }
    Start-Sleep -Milliseconds 110
}

function Wait-State([string]$label, [scriptblock]$condition) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if (& $condition) { return }
        Start-Sleep -Milliseconds 100
    } while ($timer.Elapsed.TotalSeconds -lt 12)
    throw "Timed out: $label"
}

$desktopClass = 'Fynix.Desktop.Events.v1'
if ([FynixTestDesktop]::FindWindow($desktopClass, $desktopClass) -ne [IntPtr]::Zero -or (Get-Process -Name Fynix -ErrorAction SilentlyContinue)) {
    throw 'Quit existing Fynix instances before running this test.'
}
$root = Join-Path ([IO.Path]::GetTempPath()) ('Fynix-desktop-test-' + [Guid]::NewGuid().ToString('N'))
$local = Join-Path $root 'Local'
$prefs = Join-Path $local 'QuickFind'
$folder = Join-Path $root 'Dữ liệu kiểm tra'
$process = $null
$duplicate = $null
try {
    $null = New-Item -ItemType Directory -Path $prefs,$folder
    Set-Content -LiteralPath (Join-Path $folder 'fynix-desktop-fixture.txt') 'fixture'
    @{
        folders = @($folder)
        drives = $false
        cache = $true
        hide_to_tray = $true
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $prefs 'settings.json') -Encoding utf8NoBOM
    $process = Start-Process -FilePath $exe -ArgumentList '--startup' -PassThru -Environment @{
        LOCALAPPDATA = $local
        APPDATA = $prefs
        PROGRAMDATA = $prefs
    }

    Wait-State 'desktop event window appears' {
        $process.Refresh()
        if ($process.HasExited) { throw "Fynix exited during startup (exit $($process.ExitCode))." }
        $script:eventWindow = [FynixTestDesktop]::FindWindow($desktopClass, $desktopClass)
        return $eventWindow -ne [IntPtr]::Zero
    }
    [uint32]$owner = 0
    $null = [FynixTestDesktop]::GetWindowThreadProcessId($eventWindow, [ref]$owner)
    if ($owner -ne $process.Id) { throw 'Desktop event window does not belong to the test process.' }
    Wait-State 'saved folder scope produces a cache snapshot' {
        Test-Path -LiteralPath (Join-Path $prefs 'index-v1.bin')
    }
    $cache = [Text.Encoding]::Unicode.GetString([IO.File]::ReadAllBytes((Join-Path $prefs 'index-v1.bin')))
    if (-not $cache.Contains($folder) -or -not $cache.Contains('fynix-desktop-fixture.txt')) {
        throw 'Cache does not contain the configured Unicode folder and its fixture.'
    }
    $process.Refresh()
    if ($process.MainWindowHandle -ne [IntPtr]::Zero) { throw 'Startup should not show the launcher.' }

    $duplicate = Start-Process -FilePath $exe -PassThru
    if (-not $duplicate.WaitForExit(12000) -or $duplicate.ExitCode -ne 0) { throw 'Second launch did not exit normally.' }
    Wait-State 'second launch opens the original window' {
        $process.Refresh()
        $process.MainWindowHandle -ne [IntPtr]::Zero -and $process.MainWindowTitle -eq 'Fynix'
    }
    if (-not $process.CloseMainWindow()) { throw 'Could not request close.' }
    Wait-State 'close hides the launcher without exiting' {
        $process.Refresh()
        -not $process.HasExited -and $process.MainWindowHandle -eq [IntPtr]::Zero
    }
    $null = [FynixTestDesktop]::PostMessage($eventWindow, 0x8002, [IntPtr]::Zero, [IntPtr]::new(0x0202))
    Wait-State 'tray click callback restores the launcher' {
        $process.Refresh()
        $process.MainWindowHandle -ne [IntPtr]::Zero
    }

    $hwnd = $process.MainWindowHandle
    $null = [FynixTestDesktop]::GetWindowThreadProcessId($hwnd, [ref]$owner)
    if ($owner -ne $process.Id) { throw 'Launcher window does not belong to the test process.' }
    Send-LauncherKey 9 15
    Send-LauncherKey 13 28
    Send-LauncherKey 9 15
    Send-LauncherKey 13 28
    1..6 | ForEach-Object { Send-LauncherKey 9 15 } # Done, Appearance, Remove, Add folder, fixed drives, disk cache.
    Send-LauncherKey 13 28
    # Posted keys and the settings write are asynchronous; poll instead of reading once.
    $settings = $null
    try {
        Wait-State 'disk cache toggle persists' {
            try { $script:settings = Get-Content -Raw -LiteralPath (Join-Path $prefs 'settings.json') | ConvertFrom-Json } catch { return $false }
            -not $settings.cache
        }
    } catch {}
    if (-not $settings -or $settings.cache -or !$settings.hide_to_tray -or $settings.drives -or $settings.folders[0] -ne $folder) {
        throw "The disk cache toggle did not persist without changing other settings. Last read: $($settings | ConvertTo-Json -Compress)"
    }

    Send-LauncherKey 27 1
    Send-LauncherKey 9 15
    Send-LauncherKey 13 28
    1..3 | ForEach-Object { Send-LauncherKey 9 15 } # Desktop settings, Refresh index, Quit.
    Send-LauncherKey 13 28
    if (!$process.WaitForExit(8000) -or $process.ExitCode -ne 0) { throw 'Explicit Quit did not exit normally.' }
    Wait-State 'desktop event window closes' {
        [FynixTestDesktop]::FindWindow($desktopClass, $desktopClass) -eq [IntPtr]::Zero
    }
    Write-Host 'Hidden startup, Unicode search scope, disk snapshot, second launch, close-to-tray, tray Open callback, keyboard settings and explicit Quit passed.'
} finally {
    foreach ($p in @($duplicate,$process)) {
        if ($p -and -not $p.HasExited) { $p.Kill(); $p.WaitForExit() }
    }
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse }
}
