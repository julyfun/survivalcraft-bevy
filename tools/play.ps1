[CmdletBinding()]
param(
    [string]$SaveDirectory,
    [ValidateSet('zh-CN','en-US')][string]$Locale='zh-CN',
    [switch]$Verified
)
$ErrorActionPreference='Stop'
$projectRoot=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$assetRoot=Join-Path $projectRoot 'target/desktop-assets'
& python (Join-Path $PSScriptRoot 'build_assets.py') $assetRoot
if($LASTEXITCODE) { throw 'Runtime asset staging failed.' }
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
    if($manifest.commit -notmatch '^[a-f0-9]{40,64}$') { throw 'The verified preview has no valid source revision.' }
    $changedAssets=@(& git -C $projectRoot diff --name-only --no-ext-diff $manifest.commit -- assets)
    if($LASTEXITCODE) { throw 'Could not compare the verified preview assets with the current checkout.' }
    if($changedAssets.Count) { throw 'The verified preview uses different assets. Run .\tools\play.ps1 for the current checkout.' }
    $binary=(Resolve-Path (Join-Path $projectRoot $manifest.binary)).Path
    if(!(Get-FileHash -LiteralPath $binary).Hash.Equals($manifest.sha256,[StringComparison]::OrdinalIgnoreCase)) {
        throw 'The verified preview has changed. Rebuild and verify before updating its manifest.'
    }
    $buildLabel='verified'
}
$oldSearchPath=$env:PATH
$oldAssetRoot=$env:SC_ASSETS
$gameArguments=@('--locale',$Locale)
if($SaveDirectory) { $gameArguments+=@('--save-dir',('"{0}"' -f $SaveDirectory)) }
try {
    if(!$Verified) {
        $env:SC_ASSETS=$assetRoot
    }
    $env:PATH=(Join-Path $projectRoot 'target/dev/debug/deps')+';'+(& rustc --print target-libdir)+';'+$oldSearchPath
    $process=Start-Process -FilePath $binary -WorkingDirectory $projectRoot -ArgumentList $gameArguments -WindowStyle Normal -PassThru
    Write-Output ('Started {0} game: PID {1}.' -f $buildLabel,$process.Id)
} finally {
    $env:PATH=$oldSearchPath
    $env:SC_ASSETS=$oldAssetRoot
}
