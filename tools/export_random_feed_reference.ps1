[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/random-feed-reference'),[switch]$MetadataOnly)
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_chase_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$profiles=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if($v.ContainsKey('RandomFeedBehavior')){$profiles[$v.DatabaseObject.Name]=[bool]$v['RandomFeedBehavior']['AutoFeed']}
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'metadata.json'),(ConvertTo-Json -InputObject $profiles -Depth 5 -Compress))
if($MetadataOnly){Write-Host ($profiles.Count.ToString()+' random feed profiles');return}
function Attach-RandomFeed([int]$seed,[bool]$auto){
 $script:feeder=New-ObjectOf 'Game.ComponentRandomFeedBehavior';(Read-Field $entity 'm_components').Add($feeder);Set-Field $feeder 'm_entity' $entity
 Set-Field $feeder 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 $v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v['AutoFeed']=$auto;Nav-Load $feeder $v
 Set-Field $materialAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]($seed+6))))
}
function Setup-RandomFeed([int]$seed,[bool]$auto){
 Setup-Behavior 'Ostrich' $seed
 (Read-Field $entity 'm_components').Remove($footModel)|Out-Null;(Read-Field $entity 'm_components').Add($behaviorModel);Set-Field $behaviorModel 'm_entity' $entity
 Set-Field $entity 'm_isAddedToProject' $true
 Attach-RandomFeed $seed $auto
}
function RandomFeed-State {
 $p=Read-Field $feeder 'm_feedPosition'
 return [ordered]@{phase=(Read-Field $feeder 'm_stateMachine').CurrentState;importance=$feeder.ImportanceLevel;random=(Read-Field $feeder 'm_random').State;feed_position=$(if($null-ne$p){V $p}else{$null});feed_time=(Read-Field $feeder 'm_feedTime');wait_time=(Read-Field $feeder 'm_waitTime');destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;max_positions=$behaviorPath.MaxPathfindingPositions;random_movements=$behaviorPath.UseRandomMovements;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;changed=(Read-Field $behaviorPath 'm_destinationChanged');path_next=(Read-Field $behaviorPath 'm_nextUpdateTime');feed=$behaviorModel.FeedOrder;look_random=$behaviorModel.LookRandomOrder;voice_random=(Read-Field $footSounds 'm_random').State;clip_random=(Read-Field $exAudio 'm_random').State;pitch_random=(Read-Field $materialAudio 'm_random').State;last_sound_time=(Read-Field $footSounds 'm_lastSoundTime')}
}
Setup-RandomFeed 42 $true
$run=New-ObjectOf 'Game.ComponentRunAwayBehavior';$ch=New-ObjectOf 'Game.ComponentChaseBehavior';$h=New-ObjectOf 'Game.ComponentHerdBehavior';$e=New-ObjectOf 'Game.ComponentEatPickableBehavior'
$components=@($behaviorWalk,$behaviorLook,$run,$ch,$h,$e,$feeder);$list=Read-Field $behaviorSelector 'm_behaviors';$list.Clear();foreach($c in $components){$list.Add($c)}
$selector=@();$weights=@([single]0,[single]1,[single]3,[single]5,[single]10,[single]200)
foreach($alive in @($false,$true)){Set-Property $footHealth 'Health' ([single]$(if($alive){1}else{0}))
 foreach($i in 0..5){foreach($j in ($i+1)..6){foreach($a in $weights){foreach($b in $weights){
  $levels=@([single]0,[single]0,[single]0,[single]0,[single]0,[single]0,[single]0);$levels[$i]=$a;$levels[$j]=$b
  foreach($k in 0..6){Set-Field $components[$k] 'm_importanceLevel' $levels[$k]};$behaviorSelector.Update([single](1./30.));$index=$null;foreach($k in 0..6){if($components[$k].IsActive){$index=$k}}
  $selector+=,[ordered]@{alive=$alive;levels=$levels;selected=$index}
 }}}}
}
$traces=@()
foreach($auto in @($false,$true)){foreach($seed in @(0,1,42,9217)){foreach($name in @('steady','heights','deactivate-move','deactivate-look','deactivate-feed','stuck','external-goal','replace-moving','clock-delta','airborne')){
 Setup-RandomFeed $seed $auto
 if($name-eq'heights'){foreach($x in -15..15){foreach($z in -15..15){$exTerrain.SetTopHeight($x,$z,(64+([Math]::Abs($x)*3+[Math]::Abs($z))%5))}}}
 $initial=RandomFeed-State;$elapsed=[double]0;$frames=@();$once=$false;$dt=[single](1./30.)
 for($tick=1;$tick-le720;$tick++){
  $clockDt=[single]$(if($name-eq'clock-delta'){.025}else{$dt});$elapsed += [double]$clockDt;Behavior-FrameClock (100.+$elapsed) $clockDt $tick;Nav-ClearOrders
  $phase=(Read-Field $feeder 'm_stateMachine').CurrentState;$active=$tick-ge2
  $deactivate=($name-eq'deactivate-move'-and$phase-eq'Move')-or($name-eq'deactivate-look'-and$phase-eq'LookAround')-or($name-eq'deactivate-feed'-and$phase-eq'Feed')
  if($deactivate-and!$once){$active=$false;$once=$true};$feeder.IsActive=$active
  $clear=$tick%40-eq3;if($clear){$behaviorPath.SetDestination($null,[single]0,[single]0,0,$false,$false,$false,$null)}
  $stuck=$name-eq'stuck'-and$tick%40-eq4;Set-Property $behaviorPath 'IsStuck' $stuck
  $feedAt=$null;if(($name-eq'external-goal'-and$tick-eq1)-or($name-eq'replace-moving'-and$tick%40-eq2)){$feedAt=@([single]-3.25,[single]120,[single]4.75);$feeder.Feed((Vec3 $feedAt[0] $feedAt[1] $feedAt[2]))}
  $standing=!($name-eq'airborne'-and$tick%180-lt90);Set-Property $body 'StandingOnValue' $(if($standing){[Nullable[int]]3}else{$null})
  $body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle',[type[]]@($engine.GetType('Engine.Vector3'),[single])).Invoke($null,@((Vec3 0 1 0),([single]0.45)))
  $behaviorModel.FeedOrder=$false;$behaviorModel.LookRandomOrder=$false
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $feeder.Update($dt)
  $sounds=@();foreach($sound in (Queued-Sounds)){$sounds+=,[ordered]@{name=$sound.name;volume=$sound.volume;pitch=$sound.pitch;pan=$sound.pan}}
  $frames+=,[ordered]@{tick=$tick;dt=$dt;clock_dt=$clockDt;time=$clock.GameTime;active=$active;clear=$clear;stuck=$stuck;standing=$standing;feed_at=$feedAt;position=(V $body.Position);forward=(V $body.Matrix.Forward);state=(RandomFeed-State);sounds=$sounds}
 }
 $traces+=,[ordered]@{name=$name;seed=$seed;auto=$auto;template='Ostrich';initial=$initial;frames=$frames};Write-Host "Executed original random feed $name seed$seed auto$auto"
}}}

# Actual Chase queue registration and the original SubsystemTime.NextFrame scheduler.
# No target position is captured by the production closure; it reads the current target.
$delays=@()
foreach($variant in @('same','cleared','moved','replacement')){
 Setup-Chase @{template='Cassowary';seed=42;mode=2;sky=1;target=@(.5,65,-4.5);fixed=$true}
 Attach-RandomFeed 777 $true;Set-Field $chase 'm_componentFeedBehavior' $feeder
 Set-Property $chaseTargetHealth 'Health' ([single]0)
 $chase.Attack($chaseTarget,[single]30,[single]30,$true)
 $queue=[Activator]::CreateInstance($clock.GetType().GetField('m_delayedExecutionsRequests',$flags).FieldType);Set-Field $clock 'm_delayedExecutionsRequests' $queue;$frames=@()
 for($tick=1;$tick-le20;$tick++){
  $t=100.+[double]([single]0.1)*$tick;Behavior-FrameClock $t ([single]0.1) $tick;Nav-ClearOrders;$chase.IsActive=$true
  $chase.Update([single]0.1)
  $due=@();foreach($entry in $queue){$due+=,[double]$entry.GameTime}
  $frames+=,[ordered]@{time=$t;dt=[single]0.1;phase=(Read-Field $chase 'm_stateMachine').CurrentState;importance=$chase.ImportanceLevel;random=(Read-Field $chase 'm_random').State;next=(Read-Field $chase 'm_nextUpdateTime');remaining=(Read-Field $chase 'm_chaseTime');due=$due}
  if($queue.Count-gt0){break}
 }
 if($queue.Count-ne1){throw 'Expected original Chase delayed feed callback'}
 $due=[double]$queue[0].GameTime;$targetPosition=@([single]0.5,[single]65,[single]-4.5)
 switch($variant){
  'cleared' {Set-Field $chase 'm_target' $null;$targetPosition=$null}
  'moved' {$chaseTargetBody.Position=Vec3 8.5 65 -7.5;$targetPosition=@([single]8.5,[single]65,[single]-7.5)}
  'replacement' {$replacement=New-Blank 'Game.ComponentCreature';$replacementBody=New-ObjectOf 'Game.ComponentBody';$replacementBody.Position=Vec3 -3.5 65 9.5;Set-Property $replacement 'ComponentBody' $replacementBody;Set-Field $chase 'm_target' $replacement;$targetPosition=@([single]-3.5,[single]65,[single]9.5)}
 }
 $initial=RandomFeed-State
 Set-Field $clock 'm_subsystemPlayers' (New-ObjectOf 'Game.SubsystemPlayers');Set-Field $clock 'm_subsystemUpdate' (New-ObjectOf 'Game.SubsystemUpdate')
 Set-Property $clock 'FixedTimeStep' $null
 $steps=@()
 foreach($when in @(($due-0.0000001),$due,($due+0.0000001))){
  Behavior-FrameClock ([double]$when) ([single]0) 1000;Set-Field $clock 'm_gameTimeFactor' ([single]1)
  $clock.NextFrame()
  $steps+=,[ordered]@{time=$clock.GameTime;pending=$queue.Count;state=(RandomFeed-State)}
 }
 $delays+=,[ordered]@{variant=$variant;template='Cassowary';seed=42;feed_seed=777;chase_frames=$frames;due=$due;target_at_execution=$targetPosition;initial=$initial;steps=$steps}
 Write-Host "Executed original delayed feed $variant"
}
$doc=[ordered]@{format='RANDOMFEED24/1';assemblies=$hashes;scope='Unmodified original RandomFeed.Load/Feed/Update/state closures, actual path targets/terrain top, creature voice/footstep calls and selector. Declared activation/path feedback/standing and external Feed calls; no source method patched, no whole-world or device/render claim.';profiles=$profiles;selector=$selector;traces=$traces;delays=$delays}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 36 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;selector=$selector.Count;delays=$delays.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
