# Run on an unlocked Windows desktop with PowerShell 7.4+.
param([string]$ExePath = (Join-Path $PSScriptRoot '../target/release/Fynix.exe'), [string]$TracePath)
function Trace([string]$message) { if ($TracePath) { Add-Content -LiteralPath $TracePath -Value $message } }
Trace 'smoke start'
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $ExePath).Path

Trace 'before Add-Type'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)] public struct FynixRect { public int Left, Top, Right, Bottom; }
public static class FynixActionSmoke {
    [DllImport("user32.dll", SetLastError=true)] static extern bool PostMessage(IntPtr hwnd, uint msg, UIntPtr wParam, IntPtr lParam);
    [DllImport("dwmapi.dll", SetLastError=true)] static extern int DwmGetWindowAttribute(IntPtr hwnd, int attribute, out FynixRect rect, int size);
    static void PostKey(IntPtr hwnd, uint key, int scan, bool down) {
        long value = ((long)scan << 16) | 1;
        if (!down) value |= unchecked((long)0xC0000000);
        if (!PostMessage(hwnd, down ? 0x100u : 0x101u, new UIntPtr(key), new IntPtr(value))) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
    public static void Text(IntPtr hwnd, string value) {
        foreach (char c in value) if (!PostMessage(hwnd, 0x102, new UIntPtr(c), new IntPtr(1))) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
    public static void Key(IntPtr hwnd, uint key, int scan) { PostKey(hwnd, key, scan, true); PostKey(hwnd, key, scan, false); }
    [StructLayout(LayoutKind.Explicit, Size=40)] struct Input {
        [FieldOffset(0)] public uint Type;
        [FieldOffset(8)] public ushort Key;
        [FieldOffset(12)] public uint Flags;
        [FieldOffset(8)] public int X;
        [FieldOffset(12)] public int Y;
        [FieldOffset(20)] public uint MouseFlags;
        [FieldOffset(32)] public IntPtr Extra;
    }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll", SetLastError=true)] static extern uint SendInput(uint count, Input[] inputs, int size);
    public static void CtrlK(IntPtr hwnd) { Chord(hwnd, new ushort[] {0x11, 0x4B}); }
    public static void InputKey(IntPtr hwnd, ushort key) { Chord(hwnd, new ushort[] {key}); }
    public static bool ClickAttempted;
    public static void ClickCopyPath(IntPtr hwnd) {
        for (int attempt=0; attempt<20 && GetForegroundWindow()!=hwnd; attempt++) { SetForegroundWindow(hwnd); System.Threading.Thread.Sleep(100); }
        if (GetForegroundWindow()!=hwnd) throw new InvalidOperationException("Fynix is not foreground; no pointer input was sent.");
        if (DwmGetWindowAttribute(hwnd, 9, out FynixRect rect, 16)!=0) throw new InvalidOperationException("Cannot read window bounds.");
        uint dpi=GetDpiForWindow(hwnd);
        int x=rect.Left+(rect.Right-rect.Left)/2;
        int y=rect.Top+(int)Math.Round(237.0*dpi/96.0);
        if (!SetCursorPos(x,y)) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        Input[] click={new Input{Type=0,MouseFlags=2},new Input{Type=0,MouseFlags=4}};
        uint sent=SendInput(2,click,40);
        ClickAttempted=sent>0;
        if (sent!=2) {
            try { SendInput(1,new Input[]{new Input{Type=0,MouseFlags=4}},40); } catch {}
            throw new InvalidOperationException("Mouse click injection was incomplete.");
        }
    }
    static void Chord(IntPtr hwnd, ushort[] keys) {
        for (int attempt=0; attempt<20 && GetForegroundWindow()!=hwnd; attempt++) { SetForegroundWindow(hwnd); System.Threading.Thread.Sleep(100); }
        if (GetForegroundWindow() != hwnd) throw new InvalidOperationException("Desktop prerequisite failed: expected Fynix HWND " + hwnd + ", foreground is " + GetForegroundWindow() + ". No keyboard input was injected.");
        var inputs = new Input[keys.Length * 2];
        for (int i=0; i<keys.Length; i++) {
            inputs[i] = new Input {Type=1, Key=keys[i]};
            inputs[inputs.Length-1-i] = new Input {Type=1, Key=keys[i], Flags=2};
        }
        if (SendInput((uint)inputs.Length, inputs, 40) != inputs.Length) {
            var releases = new Input[keys.Length];
            Array.Copy(inputs, keys.Length, releases, 0, keys.Length);
            SendInput((uint)releases.Length, releases, 40);
            throw new InvalidOperationException("Keyboard input injection was incomplete.");
        }
    }
    [DllImport("ole32.dll")] static extern int OleGetClipboard(out IntPtr data);
    [DllImport("ole32.dll")] static extern int OleSetClipboard(IntPtr data);
    [DllImport("ole32.dll")] static extern int OleFlushClipboard();
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] static extern IntPtr GetClipboardOwner();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint processId);
    public static uint ClipboardOwnerProcessId() {
        IntPtr owner=GetClipboardOwner();
        if (owner==IntPtr.Zero) return 0;
        GetWindowThreadProcessId(owner,out uint processId);
        return processId;
    }
    public static IntPtr SaveClipboard() {
        if (System.Threading.Thread.CurrentThread.GetApartmentState() != System.Threading.ApartmentState.STA)
            throw new InvalidOperationException("Clipboard smoke requires an STA PowerShell thread.");
        Marshal.ThrowExceptionForHR(OleGetClipboard(out IntPtr data));
        return data;
    }
    public static void RestoreClipboard(IntPtr data) {
        Marshal.ThrowExceptionForHR(OleSetClipboard(data));
        if (data != IntPtr.Zero) Marshal.ThrowExceptionForHR(OleFlushClipboard());
    }
    public static void ReleaseClipboard(IntPtr data) { if (data != IntPtr.Zero) Marshal.Release(data); }

    public static FynixRect Bounds(IntPtr hwnd) {
        if (DwmGetWindowAttribute(hwnd, 9, out FynixRect rect, 16) != 0) throw new InvalidOperationException("Cannot read Fynix window bounds.");
        return rect;
    }
}
'@

Trace 'after Add-Type'
function Wait-Height([scriptblock]$predicate, [string]$state) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 50
        $rect = [FynixActionSmoke]::Bounds($hwnd)
        $height = $rect.Bottom - $rect.Top
        if (& $predicate $height) { return $height }
    } while ($timer.Elapsed.TotalSeconds -lt 8)
    throw "Timed out waiting for $state (height=$height)."
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('FynixAction-' + [Guid]::NewGuid().ToString('N'))
$local = Join-Path $root 'Local'
$folder = Join-Path $root 'fixtures Tổng hợp & 100%'
$fixturePath = Join-Path $folder 'fynix-action-fixture.txt'
$clipboardCandidates = @($fixturePath, $folder, [IO.Path]::GetFileName($fixturePath), [IO.Path]::GetDirectoryName($folder))
$process = $null
try {
    New-Item -ItemType Directory -Path $folder | Out-Null
    Set-Content -LiteralPath $fixturePath -Value 'action fixture'
    Trace 'before Start-Process'
    $process = Start-Process -FilePath $exe -ArgumentList @('--context', '--root', ('"{0}"' -f $folder)) -PassThru -Environment @{ LOCALAPPDATA = $local }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        if ($process.HasExited) { throw "Fynix exited before the action smoke started (exit $($process.ExitCode))." }
        $hwnd = $process.MainWindowHandle
    } while ($hwnd -eq [IntPtr]::Zero -and $timer.Elapsed.TotalSeconds -lt 12)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'No Fynix window appeared.' }

    Trace "window found PID=$($process.Id) hwnd=$hwnd"
    Start-Sleep -Milliseconds 700
    $initial = [FynixActionSmoke]::Bounds($hwnd)
    $bar = $initial.Bottom - $initial.Top
    Trace 'before text'
    [FynixActionSmoke]::Text($hwnd, 'file: fynix-action-fixture')
    $null = Wait-Height { param($height) $height -gt $bar } 'fixture result'
    Start-Sleep -Milliseconds 300
    $result = [FynixActionSmoke]::Bounds($hwnd)
    $resultHeight = $result.Bottom - $result.Top
    Trace 'before CtrlK'
    [FynixActionSmoke]::CtrlK($hwnd)
    $panelHeight = Wait-Height { param($height) $height -gt ($resultHeight + 100) } 'Ctrl+K action panel'
    [FynixActionSmoke]::InputKey($hwnd, 0x28) # Select the next available action.
    [FynixActionSmoke]::InputKey($hwnd, 0x1B) # Escape returns to input.
    $finalHeight = Wait-Height { param($height) [Math]::Abs($height - $resultHeight) -le 2 } 'Escape dismissal'
    [FynixActionSmoke]::CtrlK($hwnd)
    $null = Wait-Height { param($height) $height -gt ($resultHeight + 100) } 'reopened panel'
    $savedClipboard = [FynixActionSmoke]::SaveClipboard()
    $clipboardSequence = [FynixActionSmoke]::GetClipboardSequenceNumber()
    try {
        [FynixActionSmoke]::InputKey($hwnd, 0x28)
        Start-Sleep -Milliseconds 150
        [FynixActionSmoke]::InputKey($hwnd, 0x28)
        Start-Sleep -Milliseconds 150
        Trace "before pointer Copy path foreground=$([FynixActionSmoke]::GetForegroundWindow())"
        [FynixActionSmoke]::ClickAttempted = $true
        [FynixActionSmoke]::InputKey($hwnd, 0x0D) # Enter runs the selected Copy path action.
        $null = Wait-Height { param($height) [Math]::Abs($height - $resultHeight) -le 2 } 'Copy path panel dismissal'
        $timer.Restart()
        do {
            Start-Sleep -Milliseconds 50
            $copied = Get-Clipboard -Raw
            if ($copied -ceq $fixturePath) { break }
        } while ($timer.Elapsed.TotalSeconds -lt 3)
        $afterCopySequence = [FynixActionSmoke]::GetClipboardSequenceNumber()
        if ($copied -cne $fixturePath -or $afterCopySequence -eq $clipboardSequence) {
            Trace "Copy path assertion failed copiedLength=$(([string]$copied).Length) beforeSequence=$clipboardSequence afterSequence=$afterCopySequence"
            throw 'Copy path did not write the exact fixture path.'
        }
        Trace 'Copy path dispatch matched the literal Unicode, spaces, ampersand and percent fixture path.'
    } finally {
        try {
            $sequence = [FynixActionSmoke]::GetClipboardSequenceNumber()
            if ($sequence -eq $clipboardSequence) {
                Trace 'Clipboard was not changed.'
            } elseif (-not [FynixActionSmoke]::ClickAttempted) {
                Trace 'Clipboard restore skipped because the test did not send the pointer click.'
            } else {
                $ownerBefore = [FynixActionSmoke]::ClipboardOwnerProcessId()
                $currentClipboard = Get-Clipboard -Raw
                $checkedSequence = [FynixActionSmoke]::GetClipboardSequenceNumber()
                $ownerAfter = [FynixActionSmoke]::ClipboardOwnerProcessId()
                $recognized = $clipboardCandidates -ccontains $currentClipboard
                if ($sequence -eq $checkedSequence -and $ownerBefore -in @(0, $process.Id) -and $ownerAfter -eq $ownerBefore -and $recognized) {
                    try {
                        [FynixActionSmoke]::RestoreClipboard($savedClipboard)
                        Trace 'OLE clipboard restore and flush succeeded.'
                    } catch {
                        Trace "OLE clipboard restore failed: $($_.Exception.Message)"
                        throw
                    }
                } else {
                    Trace "Clipboard restore skipped: stable sequence=$($sequence -eq $checkedSequence), ownerBefore=$ownerBefore, ownerAfter=$ownerAfter, outputRecognized=$recognized."
                }
            }
        } finally { [FynixActionSmoke]::ReleaseClipboard($savedClipboard) }
    }
    Write-Host "Ctrl+K expanded the launcher from $resultHeight to $panelHeight device pixels. Escape returned it to $finalHeight."
} catch {
    Trace "Action assertion failed: $($_ | Out-String) $($_.ScriptStackTrace)"
    throw
} finally {
    Trace 'cleanup start'
    try {
        if ($process -and -not $process.HasExited) {
            $null = $process.CloseMainWindow()
            if (-not $process.WaitForExit(2000)) {
                try { $process.Kill() } catch { Trace "Fynix Kill failed: $($_.Exception.Message)" }
                if (-not $process.WaitForExit(2000)) {
                    Trace 'Fynix did not exit after Kill.'
                    Write-Warning 'Fynix process cleanup failed; see trace.'
                }
            }
        }
        Trace 'process cleanup complete'
    } catch {
        Trace "Process cleanup failed: $($_.Exception.Message)"
        Write-Warning 'Fynix process cleanup failed; see trace.'
    }
    if (Test-Path -LiteralPath $root) {
        try { Remove-Item -LiteralPath $root -Recurse -Force }
        catch { Trace "Fixture cleanup failed: $($_.Exception.Message)"; Write-Warning 'Fixture cleanup failed; see trace.' }
    }
}
