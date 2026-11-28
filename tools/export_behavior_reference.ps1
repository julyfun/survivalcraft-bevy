[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/behavior24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_behavior.ps1')
$profiles=[ordered]@{};$directories=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$v.ContainsKey('CreatureSounds')){continue};$s=$v['CreatureSounds'];$profiles[$v.DatabaseObject.Name]=[ordered]@{walk=$v.ContainsKey('WalkAroundBehavior');look=$v.ContainsKey('LookAroundBehavior');idle=[string]$s['IdleSound'];rare=[string]$s['RareIdleSound'];minimum=[single]$s['IdleSoundMinDistance'];rare_minimum=[single]$s['RareIdleSoundMinDistance'];rare_probability=[single]$s['RareIdleSoundProbability']}
 foreach($dir in @([string]$s['IdleSound'],[string]$s['RareIdleSound'])){if($dir-and!$directories.Contains($dir)){$directories[$dir]=@($listContent.Invoke($null,@($dir))|ForEach-Object{$_.Name})}}
}
$data=Join-Path $root 'src/data/behavior24.json';$json=ConvertTo-Json -InputObject ([ordered]@{profiles=$profiles;directories=$directories}) -Depth 10 -Compress
if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$json){[IO.File]::WriteAllText($data,$json)}
$destinations=@()
foreach($terrain in @('flat','water','heights','too-high')){foreach($seed in @(0,1,42,9217)){
 Setup-Behavior 'Cow' $seed
 $cells=@();for($x=-15;$x-le15;$x++){for($z=-15;$z-le15;$z++){
  $height=if($terrain-eq'heights'){64+([Math]::Abs($x)%5)}elseif($terrain-eq'too-high'){80}else{64}
  $value=if($terrain-eq'water'-and$x-lt0){18}else{3}
  $exTerrain.SetCellValueFast($x,$height,$z,$value);$exTerrain.SetTopHeight($x,$z,$height);if($height-ne64-or$value-ne3){$cells+=,@($x,$height,$z,$value)}
 }}
 $before=(Read-Field $behaviorWalk 'm_random').State
 $destination=$behaviorWalk.GetType().GetMethod('FindDestination',$flags).Invoke($behaviorWalk,@())
 $destinations+=,[ordered]@{terrain=$terrain;seed=$seed;position=(V $body.Position);cells=$cells;before=$before;after=(Read-Field $behaviorWalk 'm_random').State;destination=(V $destination)}
}}
$traces=@()
foreach($case in @(
 @{name='stationary';seed=42;template='Cow';ticks=1200},@{name='airborne';seed=1;template='Cow';ticks=900;air=$true},
 @{name='immersed';seed=7;template='Horse';ticks=900;water=$true},@{name='death-recovery';seed=0;template='Cow';ticks=900;death=$true},
 @{name='walk-cow';seed=42;template='Cow';ticks=1200;coupled=$true},@{name='walk-horse';seed=7;template='Horse';ticks=1200;coupled=$true}
)){
 Setup-Behavior $case.template $case.seed
 $initial=[ordered]@{position=(V $body.Position);velocity=(V $body.Velocity);rotation=@($body.Rotation.X,$body.Rotation.Y,$body.Rotation.Z,$body.Rotation.W);standing=$body.StandingOnValue}
 $frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le$case.ticks;$tick++){
  $time += [double]$dt;Behavior-FrameClock $time $dt $tick;Nav-ClearOrders
  if(!$case.coupled){Set-Property $body 'StandingOnValue' $(if($case.air){$null}else{[Nullable[int]]3});Set-Property $body 'ImmersionFactor' ([single]$(if($case.water){.8}else{0}))}
  $health=[single]$(if($case.death-and$tick-ge200-and$tick-le400){0}else{1});Set-Property $footHealth 'Health' $health
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $behaviorSelector.Update($dt);$behaviorWalk.Update($dt);$behaviorLook.Update($dt);$behaviorPath.Update($dt);$navPilot.Update($dt)
  if($case.coupled){$navJump.Update($dt);$footLocomotion.Update($dt);$body.Update($dt)}
  $lookRandom=$behaviorModel.LookRandomOrder;$behaviorModel.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;health=$health;standing=$body.StandingOnValue;immersion=$body.ImmersionFactor;state=(Behavior-State);pilot=(Nav-PilotState);look_random_order=$lookRandom;look=@($footLocomotion.LookAngles.X,$footLocomotion.LookAngles.Y);look_order=@($footLocomotion.LookOrder.X,$footLocomotion.LookOrder.Y);position=(V $body.Position);velocity=(V $body.Velocity);rotation=@($body.Rotation.X,$body.Rotation.Y,$body.Rotation.Z,$body.Rotation.W);sounds=(Queued-Sounds)}
 }
 $traces+=,[ordered]@{case=(Ordered-NavCase $case);initial=$initial;loaded_speeds=@($footLocomotion.WalkSpeed,$footLocomotion.FlySpeed,$footLocomotion.SwimSpeed);frames=$frames}
 Write-Host "Executed original behavior/path/pilot/model $($case.name)"
}
$doc=[ordered]@{format='BEHAVIOR24/1';assemblies=$hashes;scope='Actual unmodified WalkAround/LookAround/BehaviorSelector and direct Pathfinding states; explicit equal-Default update order selector,walk,look,path,pilot then locomotion/body and CreatureModel. Original equal-order hash scheduling is not deterministic across processes; server declares stable order. FourLeggedModel has zero gait coefficients to isolate actual base CreatureModel random look, without Animate or graphics. No full behavior set/A-star or source device playback claim. Engine frame clock declared equal to simulation clock as in prior Body probes.';destinations=$destinations;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;destinations=$destinations.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
