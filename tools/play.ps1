[CmdletBinding()]
param(
    [string]$SaveDirectory=(Join-Path $env:LOCALAPPDATA 'SurvivalcraftBevy/manual-home'),
    [ValidateSet('zh-CN','en-US')][string]$Locale='zh-CN',
    [switch]$Verified
)
$ErrorActionPreference='Stop'
$projectRoot=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$fontMissing=@(12,18,24,32 | Where-Object { !(Test-Path -LiteralPath (Join-Path $projectRoot "assets/imported/Fonts/Pericles$_.ttf")) })
if($fontMissing.Count) {
    & python (Join-Path $PSScriptRoot 'import_native_fonts.py')
    if($LASTEXITCODE) { throw 'Original UI font import failed; install the README Python dependencies first.' }
}
$manifestPath=Join-Path $projectRoot 'target/user-feedback-preview.json'
if(!$Verified) {
    # The normal entry point always builds and launches the current checkout.
    Push-Location -LiteralPath $projectRoot
    try { & cargo build-dev; $result=$LASTEXITCODE }
    finally { Pop-Location }
    if($result) { throw "Current development build failed (exit $result)." }
    $binary=(Resolve-Path (Join-Path $projectRoot 'target/dev/debug/survivalcraft-bevy.exe')).Path
    # Keep the compiler's output unlocked while the player uses this build.
    $buildHash=(Get-FileHash -LiteralPath $binary).Hash.ToLowerInvariant()
    $runningBinary=Join-Path $projectRoot ('target/dev/debug/survivalcraft-bevy-play-{0}.exe' -f $buildHash.Substring(0,16))
    if(!(Test-Path -LiteralPath $runningBinary)) { Copy-Item -LiteralPath $binary -Destination $runningBinary }
    if((Get-FileHash -LiteralPath $runningBinary).Hash.ToLowerInvariant() -ne $buildHash) { throw 'Development launch copy hash mismatch.' }
    $binary=$runningBinary
    $buildLabel='current development'
} else {
    if(!(Test-Path -LiteralPath $manifestPath)) { throw 'No verified preview manifest is available.' }
    $manifest=Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $binary=(Resolve-Path (Join-Path $projectRoot $manifest.binary)).Path
    if(!(Get-FileHash -LiteralPath $binary).Hash.Equals($manifest.sha256,[StringComparison]::OrdinalIgnoreCase)) {
        throw 'The verified preview has changed. Rebuild and verify before updating its manifest.'
    }
    $buildLabel='verified'
}
$oldSearchPath=$env:PATH
try {
    $env:PATH=(Join-Path $projectRoot 'target/dev/debug/deps')+';'+(& rustc --print target-libdir)+';'+$oldSearchPath
    $process=Start-Process -FilePath $binary -WorkingDirectory $projectRoot -ArgumentList @('--locale',$Locale,'--save-dir',('"{0}"' -f $SaveDirectory)) -WindowStyle Normal -PassThru
    Write-Output ('Started {0} game: PID {1}. Saves: {2}' -f $buildLabel,$process.Id,$SaveDirectory)
} finally { $env:PATH=$oldSearchPath }
