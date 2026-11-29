# Run on an unlocked Windows desktop in PowerShell 7.4+.
param([string]$ExePath = (Join-Path $PSScriptRoot '../target/release/Fynix.exe'))
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $ExePath).Path

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LauncherTest {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("dwmapi.dll")]
    public static extern int DwmGetWindowAttribute(IntPtr hwnd, int attribute, out Rect rect, int size);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint process);
    [DllImport("user32.dll")]
    public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern UIntPtr GetClassLongPtrW(IntPtr hwnd, int index);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hwnd, uint message, UIntPtr wParam, IntPtr lParam);
}
'@

function Get-LauncherBounds {
    $rect = [LauncherTest+Rect]::new()
    if ([LauncherTest]::DwmGetWindowAttribute($hwnd, 9, [ref]$rect, 16) -ne 0) { throw 'Cannot get launcher bounds.' }
    $rect
}

function Send-LauncherText([string]$text) {
    foreach ($ch in $text.ToCharArray()) {
        if (-not [LauncherTest]::PostMessage($hwnd, 0x102, [UIntPtr]::new([uint32]$ch), [IntPtr]::new(1))) {
            throw 'Could not send text to the launcher.'
        }
    }
}

function Send-LauncherKey([uint32]$key, [int]$scan) {
    $press = ($scan -shl 16) -bor 1
    $release = $press -bor 0xC0000000 # Previous-state and transition bits.
    if (-not [LauncherTest]::PostMessage($hwnd, 0x100, [UIntPtr]::new($key), [IntPtr]::new($press)) -or
        -not [LauncherTest]::PostMessage($hwnd, 0x101, [UIntPtr]::new($key), [IntPtr]::new($release))) {
        throw "Could not send key $key to the launcher."
    }
}

function Wait-Height($predicate, [string]$state) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        $rect = Get-LauncherBounds
        $height = $rect.Bottom - $rect.Top
        if ([Math]::Abs($rect.Top - $initial.Top) -gt 1 -or $rect.Right - $rect.Left -ne $initial.Right - $initial.Left) {
            throw "The launcher shifted or changed width in state: $state."
        }
        if (& $predicate $height) { return $height }
    } while ($timer.Elapsed.TotalSeconds -lt 8)
    throw "Unexpected height in state: $state (last height: $height)."
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('Fynix-ui-' + [Guid]::NewGuid().ToString('N'))
$downloads = Join-Path $root 'Downloads'
$process = $null
New-Item -ItemType Directory -Path $downloads | Out-Null
try {
    1..3 | ForEach-Object {
        New-Item -ItemType File -Path (Join-Path $downloads "qfpanel$_ - Tổng hợp tiếng Việt, Ánh sáng và đường dẫn.txt") | Out-Null
    }
    # Folder context uses the same layout without taking the desktop instance lock.
    $arguments = @('--context', '--root', ('"{0}"' -f $downloads))
    $process = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -Environment @{
        LOCALAPPDATA = Join-Path $root 'Local'
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        if ($process.HasExited) { throw "Launcher exited before showing a window (exit $($process.ExitCode))." }
        $hwnd = $process.MainWindowHandle
    } while ($hwnd -eq [IntPtr]::Zero -and $timer.Elapsed.TotalSeconds -lt 12)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'No launcher window appeared.' }

    [uint32]$owner = 0
    $null = [LauncherTest]::GetWindowThreadProcessId($hwnd, [ref]$owner)
    if ($owner -ne $process.Id) { throw 'Window does not belong to the test launcher.' }
    if ($process.MainWindowTitle -ne 'Fynix') { throw 'Expected the Fynix window title.' }
    if ([LauncherTest]::GetClassLongPtrW($hwnd, -14) -eq [UIntPtr]::Zero) { throw 'The Fynix window icon was not loaded.' }
    Start-Sleep -Milliseconds 700
    $initial = Get-LauncherBounds
    $bar = $initial.Bottom - $initial.Top
    $dpi = [LauncherTest]::GetDpiForWindow($hwnd)
    if ($dpi -eq 0 -or $bar -gt [Math]::Ceiling(60 * $dpi / 96)) { throw 'Expected only the compact bar at startup.' }
    Send-LauncherText '   '
    $null = Wait-Height { param($h) $h -eq $bar } 'whitespace'
    Send-LauncherText 'qfpanel'
    $many = Wait-Height { param($h) $h -ge ($bar * 3) } 'three results'
    Send-LauncherText '1'
    $one = Wait-Height { param($h) $h -gt ($bar * 2) -and $h -lt $many } 'one result'
    Send-LauncherText 'z' # This character is not in any fixture name, including its extension.
    $empty = Wait-Height { param($h) $h -gt $bar -and $h -lt ($bar * 2) } 'no matches'
    1..12 | ForEach-Object { Send-LauncherKey 8 14 }
    $null = Wait-Height { param($h) $h -eq $bar } 'cleared'
    Send-LauncherKey 9 15 # Tab moves from the input to Settings.
    Start-Sleep -Milliseconds 100
    Send-LauncherKey 13 28
    $null = Wait-Height { param($h) $h -gt ($bar * 2) } 'options'
    Send-LauncherKey 27 1
    $null = Wait-Height { param($h) $h -eq $bar } 'closed options'
    Write-Host 'Fynix window title and icon confirmed. Settings opened with Tab/Enter and closed with Escape.'
    Write-Host "Launcher height in device pixels: blank $bar, three results $many, one result $one, no matches $empty, cleared $bar."
} finally {
    if ($process -and -not $process.HasExited) {
        $null = $process.CloseMainWindow()
        if (-not $process.WaitForExit(2000)) { $process.Kill(); $process.WaitForExit() }
    }
    Remove-Item -LiteralPath $root -Recurse
}
