[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/behavior24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_behavior.ps1')
Setup-Behavior
$all=$game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)
$traces=@()
foreach($v in $all){if(!$v.ContainsKey('CreatureSounds')){continue};foreach($seed in @(0,1,42)){
 Nav-Load $footSounds $v['CreatureSounds'];Set-Field $footSounds 'm_lastSoundTime' ([double]-1000)
 Set-Field $footSounds 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed)))
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]($seed+17))))
 (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position)
 $frames=@();$i=0
 foreach($time in @(0.,.5,1.,1.0000001,2.,2.0000002,3.1,4.1,4.1000001,5.2,10.,12.,12.0000001,13.2,14.3,20.,26.3,40.,41.,42.,60.,80.,100.,120.)){
  $skip=($i%3-eq0);$i++;Set-Field $clock 'm_gameTime' ([double]$time);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $footSounds.PlayIdleSound($skip)
  $frames+=,[ordered]@{time=[double]$time;skip=$skip;random=(Read-Field $footSounds 'm_random').State;last=(Read-Field $footSounds 'm_lastSoundTime');clips=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)}
 }
 $traces+=,[ordered]@{template=$v.DatabaseObject.Name;seed=$seed;frames=$frames}
}}
$doc=[ordered]@{format='CREATURE-VOICE24/1';assemblies=$hashes;scope='Actual original CreatureSounds.Load/PlayIdleSound and audio queue; actual inherited rare-idle names, strict one/twelve second gates, rare RNG before cooldown, real directory order, no device playback claim.';traces=$traces}
$file=Join-Path $OutputDirectory 'voices.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 22 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'voices-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;calls=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
