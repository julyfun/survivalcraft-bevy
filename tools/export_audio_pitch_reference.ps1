[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/materialaudio24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$method=$game.GetType('Game.AudioManager').GetMethod('ToEnginePitch',$sf);$samples=@()
foreach($i in -2048..2048){$pitch=[single]($i/1024.);$samples+=,[ordered]@{pitch=$pitch;speed=$method.Invoke($null,@($pitch))}}
$doc=[ordered]@{format='AUDIO-PITCH24/1';assemblies=$hashes;scope='Actual unmodified AudioManager.ToEnginePitch; f32 input/output, no device playback.';samples=$samples}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'pitch.json'),(ConvertTo-Json -InputObject $doc -Depth 10 -Compress))
Write-Host "Actual original audio pitch samples $($samples.Count)"
