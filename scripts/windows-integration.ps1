# Optional current-user Explorer integration and startup. No elevation.
param(
    [Parameter(Mandatory=$true)]
    [ValidateSet('Install','Uninstall')]
    [string]$Action,
    [string]$ExePath = (Join-Path $PSScriptRoot '..\target\release\quickfind-prototype.exe'),
    [switch]$Startup
)
$ErrorActionPreference='Stop'
$keys=@('Software\Classes\Directory\shell\QuickFind.Search','Software\Classes\Directory\Background\shell\QuickFind.Search')
$runKey='Software\Microsoft\Windows\CurrentVersion\Run'
if($Action -eq 'Uninstall'){
    foreach($path in $keys){[Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($path,$false)}
    $run=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($runKey,$true)
    if($null -ne $run){try{$run.DeleteValue('QuickFind',$false)}finally{$run.Dispose()}}
    Write-Host 'QuickFind Explorer entries and startup registration removed.'
    return
}
$exe=(Resolve-Path -LiteralPath $ExePath).ProviderPath
if([IO.Path]::GetExtension($exe) -ne '.exe' -or -not (Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Provide a QuickFind executable.'}
foreach($path in $keys){
    $key=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($path)
    try{
        $key.SetValue('','Search with QuickFind')
        $key.SetValue('Icon',$exe)
        $command=$key.CreateSubKey('command')
        try{
            $placeholder=if($path.Contains('\Background\')){'%V'}else{'%1'}
            # Appending \. avoids the trailing-backslash-before-quote ambiguity for drive roots.
            $command.SetValue('',('"{0}" --context --root "{1}\."' -f $exe,$placeholder))
        }finally{$command.Dispose()}
    }finally{$key.Dispose()}
}
if($Startup){
    $run=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($runKey)
    try{$run.SetValue('QuickFind',('"{0}"' -f $exe))}finally{$run.Dispose()}
}
Write-Host 'Explorer integration installed. On Windows 11 use Show more options if needed.'
