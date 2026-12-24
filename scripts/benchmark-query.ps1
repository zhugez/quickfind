# Query/motion benchmark. Sends only posted WM_CHAR/WM_KEYDOWN messages to the Fynix window it started.
# No SendInput, pointer or clipboard use. Each launch opens a focused Fynix context window.
param(
    [Parameter(Mandatory)][string]$BaselineExe,
    [Parameter(Mandatory)][string]$CandidateExe,
    [Parameter(Mandatory)][string]$Corpus,
    [Parameter(Mandatory)][string]$Output,
    [string]$Query = 'report',
    [int]$Runs = 10,
    [int]$IdleSeconds = 5
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output" }
Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
[StructLayout(LayoutKind.Sequential)] public struct FynixBenchRect { public int Left, Top, Right, Bottom; }
public static class FynixQueryBench {
    [DllImport("user32.dll", SetLastError=true)] static extern bool PostMessage(IntPtr h, uint m, UIntPtr w, IntPtr l);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out FynixBenchRect r, int s);
    [DllImport("winmm.dll")] public static extern uint timeBeginPeriod(uint p);
    [DllImport("winmm.dll")] public static extern uint timeEndPeriod(uint p);
    public static FynixBenchRect Bounds(IntPtr h) {
        if (DwmGetWindowAttribute(h, 9, out FynixBenchRect r, 16) != 0) throw new InvalidOperationException("Cannot read Fynix window bounds.");
        return r;
    }
    static void Post(IntPtr h, uint m, uint w, long l) {
        if (!PostMessage(h, m, new UIntPtr(w), new IntPtr(l))) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
    static void Backspace(IntPtr h, int n) {
        for (int i = 0; i < n; i++) { Post(h, 0x100, 0x08, (0x0EL << 16) | 1); Post(h, 0x101, 0x08, (0x0EL << 16) | 1 | unchecked((long)0xC0000000)); }
    }
    // Samples "ms:top:height" whenever the DWM frame changes; stops after stableMs without change.
    public static string TypeAndTrack(IntPtr h, string text, int backspaces, int delayMs, int timeoutMs, int stableMs) {
        var sw = Stopwatch.StartNew();
        var r = Bounds(h);
        int lastH = r.Bottom - r.Top, lastT = r.Top;
        double lastChange = 0;
        var sb = new StringBuilder();
        sb.AppendFormat("0:{0}:{1}", lastT, lastH);
        foreach (char c in text) Post(h, 0x102, c, 1);
        bool cleared = backspaces == 0;
        while (sw.ElapsedMilliseconds < timeoutMs) {
            if (!cleared && sw.ElapsedMilliseconds >= delayMs) { Backspace(h, backspaces); cleared = true; lastChange = sw.Elapsed.TotalMilliseconds; }
            System.Threading.Thread.Sleep(1);
            r = Bounds(h);
            int hh = r.Bottom - r.Top;
            double now = sw.Elapsed.TotalMilliseconds;
            if (hh != lastH || r.Top != lastT) {
                lastH = hh; lastT = r.Top; lastChange = now;
                sb.AppendFormat(System.Globalization.CultureInfo.InvariantCulture, ";{0:F1}:{1}:{2}", now, lastT, lastH);
            } else if (cleared && now - lastChange >= stableMs && sb.Length > 0 && (sb.ToString().IndexOf(';') >= 0 || now >= stableMs * 3)) break;
        }
        return sb.ToString();
    }
}
'@
$corpusPath = (Resolve-Path -LiteralPath $Corpus).Path
$builds = [ordered]@{ baseline = (Resolve-Path -LiteralPath $BaselineExe).Path; candidate = (Resolve-Path -LiteralPath $CandidateExe).Path }
$rows = [Collections.Generic.List[object]]::new()
$null = [FynixQueryBench]::timeBeginPeriod(1)

function Add-Row($name, $run, $phase, $samples, $cpu, $ws) {
    $rows.Add([pscustomobject]@{ build = $name; run = $run; phase = $phase; samples = $samples; idle_cpu_ms = $cpu; working_set_mb = $ws })
}

function Measure-Query([string]$name, [string]$exe, [int]$run) {
    $local = Join-Path ([IO.Path]::GetTempPath()) ('FynixBench-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $local | Out-Null
    $process = $null
    try {
        $process = Start-Process -FilePath $exe -ArgumentList @('--context', '--root', ('"{0}"' -f $corpusPath)) -PassThru -Environment @{ LOCALAPPDATA = $local }
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 20
            $process.Refresh()
            if ($process.HasExited) { throw "$name exited during startup (exit $($process.ExitCode))." }
        } while ($process.MainWindowHandle -eq [IntPtr]::Zero -and $timer.Elapsed.TotalSeconds -lt 20)
        $hwnd = $process.MainWindowHandle
        if ($hwnd -eq [IntPtr]::Zero) { throw "$name showed no window within 20 s." }
        Start-Sleep -Seconds 3
        $len = $Query.Length
        Add-Row $name $run 'expand' ([FynixQueryBench]::TypeAndTrack($hwnd, $Query, 0, 0, 4000, 500)) '' ''
        Start-Sleep -Seconds 1
        $process.Refresh(); $cpu = $process.TotalProcessorTime.TotalMilliseconds
        Start-Sleep -Seconds $IdleSeconds
        $process.Refresh()
        Add-Row $name $run 'idle_results' '' ([Math]::Round($process.TotalProcessorTime.TotalMilliseconds - $cpu, 1)) ([Math]::Round($process.WorkingSet64 / 1MB, 1))
        Add-Row $name $run 'contract' ([FynixQueryBench]::TypeAndTrack($hwnd, '', $len, 0, 3000, 500)) '' ''
        Start-Sleep -Milliseconds 500
        Add-Row $name $run 'reverse60' ([FynixQueryBench]::TypeAndTrack($hwnd, $Query, $len, 60, 4000, 500)) '' ''
        $process.Refresh()
        if ($process.HasExited -or -not $process.Responding) { throw "$name stopped responding during run $run." }
    } finally {
        if ($process -and -not $process.HasExited) {
            $null = $process.CloseMainWindow()
            if (-not $process.WaitForExit(3000)) { $process.Kill(); $null = $process.WaitForExit(3000) }
        }
        Remove-Item -LiteralPath $local -Recurse -Force -ErrorAction SilentlyContinue
    }
}

try {
    for ($run = 1; $run -le $Runs; $run++) {
        $order = if ($run % 2) { @('baseline', 'candidate') } else { @('candidate', 'baseline') }
        foreach ($name in $order) { Measure-Query $name $builds[$name] $run }
    }
} finally {
    $null = [FynixQueryBench]::timeEndPeriod(1)
    $rows | Export-Csv -LiteralPath $Output -NoTypeInformation -Encoding utf8
}
Write-Host "Wrote $($rows.Count) rows to $Output"
