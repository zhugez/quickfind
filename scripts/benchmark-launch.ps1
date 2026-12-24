# Launch-only benchmark: no keyboard, pointer or clipboard input is sent.
# Each launch opens a focused Fynix context window. Run it only when no one is typing on the desktop.
param(
    [Parameter(Mandatory)][string]$BaselineExe,
    [Parameter(Mandatory)][string]$CandidateExe,
    [Parameter(Mandatory)][string]$Corpus,
    [Parameter(Mandatory)][string]$Output,
    [int]$Runs = 5,
    [int]$SettleSeconds = 3,
    [int]$IdleSeconds = 5
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output" }
$corpusPath = (Resolve-Path -LiteralPath $Corpus).Path
$builds = [ordered]@{ baseline = (Resolve-Path -LiteralPath $BaselineExe).Path; candidate = (Resolve-Path -LiteralPath $CandidateExe).Path }
$rows = [Collections.Generic.List[object]]::new()

function Measure-Launch([string]$name, [string]$exe, [int]$run) {
    $local = Join-Path ([IO.Path]::GetTempPath()) ('FynixBench-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $local | Out-Null
    $process = $null
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Process -FilePath $exe -ArgumentList @('--context', '--root', ('"{0}"' -f $corpusPath)) -PassThru -Environment @{ LOCALAPPDATA = $local }
        do {
            Start-Sleep -Milliseconds 10
            $process.Refresh()
            if ($process.HasExited) { throw "$name exited during startup (exit $($process.ExitCode))." }
        } while ($process.MainWindowHandle -eq [IntPtr]::Zero -and $timer.Elapsed.TotalSeconds -lt 20)
        if ($process.MainWindowHandle -eq [IntPtr]::Zero) { throw "$name showed no window within 20 s." }
        $windowMs = $timer.Elapsed.TotalMilliseconds
        Start-Sleep -Seconds $SettleSeconds
        $process.Refresh()
        $cpuBefore = $process.TotalProcessorTime.TotalMilliseconds
        Start-Sleep -Seconds $IdleSeconds
        $process.Refresh()
        $rows.Add([pscustomobject]@{
            build = $name; run = $run; window_ms = [Math]::Round($windowMs, 1)
            idle_cpu_ms = [Math]::Round($process.TotalProcessorTime.TotalMilliseconds - $cpuBefore, 1)
            idle_seconds = $IdleSeconds
            working_set_mb = [Math]::Round($process.WorkingSet64 / 1MB, 1)
            private_mb = [Math]::Round($process.PrivateMemorySize64 / 1MB, 1)
            peak_working_set_mb = [Math]::Round($process.PeakWorkingSet64 / 1MB, 1)
            responding = $process.Responding
        })
    } finally {
        if ($process -and -not $process.HasExited) {
            $null = $process.CloseMainWindow()
            if (-not $process.WaitForExit(3000)) { $process.Kill(); $null = $process.WaitForExit(3000) }
        }
        Remove-Item -LiteralPath $local -Recurse -Force -ErrorAction SilentlyContinue
    }
}

for ($run = 1; $run -le $Runs; $run++) {
    # Alternate order so neither build always gets the warmer file cache.
    $order = if ($run % 2) { @('baseline', 'candidate') } else { @('candidate', 'baseline') }
    foreach ($name in $order) { Measure-Launch $name $builds[$name] $run }
}
$rows | Export-Csv -LiteralPath $Output -NoTypeInformation -Encoding utf8
foreach ($name in $builds.Keys) {
    $set = $rows | Where-Object build -eq $name
    $stats = foreach ($field in 'window_ms', 'idle_cpu_ms', 'working_set_mb', 'private_mb') {
        $values = @($set.$field | Sort-Object)
        '{0} median={1} min={2} max={3}' -f $field, $values[[int][Math]::Floor($values.Count / 2)], $values[0], $values[-1]
    }
    Write-Host "$name ($($set.Count) runs): $($stats -join '; ')"
}
