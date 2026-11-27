[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/materialaudio24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$pitchSeed=[int](42-bxor0x534d5049);$clipSeed=[int](42-bxor0x534d434c);Setup-MaterialAudio $pitchSeed $clipSeed
$listeners=Read-Field $exAudio 'm_listenerPositions';$listeners.Clear();$listeners.Add((Vec3 0.5 66.54875 4.5));$calls=@()
foreach($i in 0..72){
 $value=if($i-lt13){15}else{21-bor(17-shl14)};$position=if($i-lt13){Vec3 0 66 1}else{Vec3 2 66 1};$loudness=[single]$(if($i-eq12){2}else{1})
 Set-Field $clock 'm_gameTime' ([double]($i/30.));(Read-Field $exAudio 'm_queuedSounds').Clear()
 $before=[ordered]@{pitch=(Read-Field $materialAudio 'm_random').State;clips=(Read-Field $exAudio 'm_random').State}
 $materialAudio.PlayImpactSound($value,$position,$loudness)
 $calls+=,[ordered]@{index=$i;value=$value;before=$before;sound=(Queued-Sounds)[0];after=[ordered]@{pitch=(Read-Field $materialAudio 'm_random').State;clips=(Read-Field $exAudio 'm_random').State}}
}
$doc=[ordered]@{format='MATERIAL-AUDIO-STREAM24/1';assemblies=$hashes;scope='Actual unmodified PlayImpactSound at the explicitly assigned production test-world audio seeds. First 13 glass calls then painted wood. Pitch/clip sequence is independent of loudness and scheduling, which are checked separately.';pitch_seed=$pitchSeed;clip_seed=$clipSeed;calls=$calls}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'stream.json'),(ConvertTo-Json -InputObject $doc -Depth 18 -Compress))
Write-Host "Actual source material audio stream $($calls.Count) calls"
