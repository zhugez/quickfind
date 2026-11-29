# Headless shell integration test; no real file associations are modified.
$ErrorActionPreference='Stop'
$exe=(Resolve-Path '.\target\release\Fynix.exe').Path
$version=(Get-Item -LiteralPath $exe).VersionInfo
if($version.ProductName -ne 'Fynix' -or $version.OriginalFilename -ne 'Fynix.exe' -or $version.FileVersion -notmatch '^\d+\.\d+\.\d+\.0$'){throw 'Fynix version metadata is missing or invalid.'}
$root=Join-Path ([IO.Path]::GetTempPath()) ('Fynix launch '+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
try{
    $marker=Join-Path $root 'launched.txt'
    $link=Join-Path $root 'test shortcut.lnk'
    $wsh=New-Object -ComObject WScript.Shell
    $shortcut=$wsh.CreateShortcut($link)
    $shortcut.TargetPath=Join-Path $env:SystemRoot 'System32\cmd.exe'
    $shortcut.Arguments='/d /c echo launched>launched.txt'
    $shortcut.WorkingDirectory=$root
    $shortcut.WindowStyle=7
    $shortcut.Save()
    $p=Start-Process -FilePath $exe -ArgumentList @('--open',('"{0}"' -f $link)) -Wait -PassThru
    if($p.ExitCode -ne 0){throw "Shell rejected shortcut (exit $($p.ExitCode))"}
    for($i=0;$i -lt 50 -and -not (Test-Path -LiteralPath $marker);$i++){Start-Sleep -Milliseconds 200}
    if(-not (Test-Path -LiteralPath $marker)){throw 'Shortcut did not execute its target'}
    if((Get-Content -LiteralPath $marker -Raw).Trim() -ne 'launched'){throw 'Unexpected shortcut output'}
    $missing=Join-Path $root 'missing file.txt'
    $p=Start-Process -FilePath $exe -ArgumentList @('--open',('"{0}"' -f $missing)) -Wait -PassThru
    if($p.ExitCode -eq 0){throw 'Missing target incorrectly returned success'}
    Write-Host 'Windows shortcut execution and missing-file checks passed.'
}finally{Remove-Item -LiteralPath $root -Recurse -Force}
