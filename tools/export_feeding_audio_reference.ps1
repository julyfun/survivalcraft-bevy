[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/feeding-audio-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$directories=[ordered]@{}
foreach($dir in @('Audio/Creatures/HumanEat','Audio/Creatures/MaleMoan','Audio/Creatures/MalePuke')){$directories[$dir]=@($listContent.Invoke($null,@($dir))|ForEach-Object{$_.Name})}
$cases=[Collections.Generic.List[object]]::new()
foreach($directory in $directories.Keys){foreach($distance in @(0,1,3,15,128)){
 Setup-MaterialAudio 42 17
 Set-Field $clock 'm_gameTime' ([double]12)
 $listeners=Read-Field $exAudio 'm_listenerPositions';$listeners.Clear();$listeners.Add((Vec3 ([single]$distance) 0 0))
 (Read-Field $exAudio 'm_queuedSounds').Clear()
 $minimum=[single]$(if($directory-eq'Audio/Creatures/HumanEat'){2}else{4})
 $before=(Read-Field $exAudio 'm_random').State
 $exAudio.PlayRandomSound($directory,[single]1,[single]0.125,(Vec3 0 0 0),$minimum,[single]0)
 $cases.Add([ordered]@{directory=$directory;listener=@([single]$distance,[single]0,[single]0);minimum=$minimum;before=$before;after=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)})
}}
$doc=[ordered]@{format='FEEDINGAUDIO24/1';assemblies=$hashes;scope='Actual ContentManager.Initialize/List order and unmodified SubsystemAudio.PlayRandomSound at explicit zero delay; real queue, attenuation and clip RNG, no device update.';directories=$directories;cases=$cases}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),($doc|ConvertTo-Json -Depth 24 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
Write-Host "Captured actual feeding audio $($cases.Count) cases / $($directories.Count) directories"
