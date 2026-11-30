[CmdletBinding()]
param(
    [string]$SaveDirectory=(Join-Path $env:LOCALAPPDATA 'SurvivalcraftBevy/manual-home'),
    [ValidateSet('zh-CN','en-US')][string]$Locale='zh-CN'
)
$ErrorActionPreference='Stop'
$projectRoot=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$fontMissing=@(12,18,24,32 | Where-Object { !(Test-Path -LiteralPath (Join-Path $projectRoot "assets/imported/Fonts/Pericles$_.ttf")) })
if($fontMissing.Count) {
    & python (Join-Path $PSScriptRoot 'import_native_fonts.py')
    if($LASTEXITCODE) { throw 'Original UI font import failed; install the README Python dependencies first.' }
}
$manifestPath=Join-Path $projectRoot 'target/user-feedback-preview.json'
if(!(Test-Path -LiteralPath $manifestPath)) {
    Push-Location -LiteralPath $projectRoot
    try { & cargo dev -- --locale $Locale --save-dir $SaveDirectory; $result=$LASTEXITCODE }
    finally { Pop-Location }
    exit $result
}
$manifest=Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
$binary=(Resolve-Path (Join-Path $projectRoot $manifest.binary)).Path
if(!(Get-FileHash -LiteralPath $binary).Hash.Equals($manifest.sha256,[StringComparison]::OrdinalIgnoreCase)) {
    throw 'The verified preview has changed. Rebuild and verify before updating its manifest.'
}
$oldSearchPath=$env:PATH
try {
    $env:PATH=(Join-Path $projectRoot 'target/dev/debug/deps')+';'+(& rustc --print target-libdir)+';'+$oldSearchPath
    $process=Start-Process -FilePath $binary -WorkingDirectory $projectRoot -ArgumentList @('--locale',$Locale,'--save-dir',('"{0}"' -f $SaveDirectory)) -WindowStyle Normal -PassThru
    Write-Output ('Started verified game: PID {0}. Saves: {1}' -f $process.Id,$SaveDirectory)
} finally { $env:PATH=$oldSearchPath }
