[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/eating-reference'),[switch]$MetadataOnly)
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_chase_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$profiles=[ordered]@{};$foodTypes=@();$typeNames=@()
$blocks=$game.GetType('Game.BlocksManager').GetProperty('Blocks').GetValue($null)
foreach($b in $blocks){$foodTypes+=,[int]$b.FoodType;$typeNames+=,$b.GetType().Name}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$v.ContainsKey('EatPickableBehavior')){continue};$f=$v['EatPickableBehavior']['FoodFactors'];$factors=@([single]0,[single]0,[single]0,[single]0,[single]0,[single]0)
 foreach($pair in $f){$index=[int][Enum]::Parse($game.GetType('Game.FoodType'),[string]$pair.Key);$factors[$index]=[single]$pair.Value}
 $profiles[$v.DatabaseObject.Name]=$factors
}
$metadata=[ordered]@{profiles=$profiles;food_types=$foodTypes};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'metadata.json'),(ConvertTo-Json -InputObject $metadata -Depth 20 -Compress))
$examples=@();foreach($i in 0..($foodTypes.Count-1)){if($foodTypes[$i]-gt0){$examples+=,[ordered]@{id=$i;food_type=$foodTypes[$i];type=$typeNames[$i]}}}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'food-examples.json'),(ConvertTo-Json -InputObject $examples -Depth 8))
function Setup-Eat([string]$template='Cow_Brown',[int]$seed=42){
 Setup-Behavior $template $seed
 (Read-Field $entity 'm_components').Remove($footModel)|Out-Null;(Read-Field $entity 'm_components').Add($behaviorModel);Set-Field $behaviorModel 'm_entity' $entity
 Set-Field $entity 'm_isAddedToProject' $true
 $script:eatSub=New-ObjectOf 'Game.SubsystemPickables';(Read-Field $exSub.Project 'm_subsystems').Add($eatSub);Set-Field $eatSub 'm_project' $exSub.Project
 Set-Field $eatSub 'm_subsystemGameInfo' $navInfo;Set-Field $eatSub 'm_subsystemTime' $clock;Set-Field $eatSub 'm_subsystemTerrain' $exSub
 # Allocate an ordinary original component at a fixed hash phase; no method is patched.
 $script:eater=$null
 for($attempt=0;$attempt-lt20000;$attempt++){ $candidate=New-ObjectOf 'Game.ComponentEatPickableBehavior';if(($candidate.GetHashCode()%100)-eq0){$script:eater=$candidate;break} }
 if($null-eq$eater){throw 'Could not allocate fixed-phase original component'}
 (Read-Field $entity 'm_components').Add($eater);Set-Field $eater 'm_entity' $entity
 Nav-Load $eater $navValues['EatPickableBehavior'];Set-Field $eater 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 Set-Field $materialAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]($seed+6))))
 Set-Property $body 'StandingOnValue' ([Nullable[int]]3)
 $script:eatItems=[ordered]@{};$script:eatNames=[ordered]@{}
 $script:eatOrigin=100.+[double]($eater.GetHashCode()%100)*.01
}
function Add-EatItem([int]$id,[int]$value,[int]$count,$position){
 $p=$eatSub.AddPickable($value,$count,(Vec3 $position[0] $position[1] $position[2]),(Vec3 0 0 0),$null);$eatItems[[string]$id]=$p;return ,$p
}
function Eat-Id($p){if($null-eq$p){return $null};foreach($k in $eatItems.Keys){if([object]::ReferenceEquals($eatItems[$k],$p)){return [int]$k}};throw 'Unknown original pickable identity'}
function Remove-EatItem([int]$id){$p=$eatItems[[string]$id];$eater.GetType().GetMethod('PickableRemoved',$flags).Invoke($eater,@($p))|Out-Null;(Read-Field $eatSub 'm_pickables').Remove($p)|Out-Null}
function Eat-State {
 $cache=@();foreach($p in (Read-Field $eater 'm_pickables').Keys){$cache+=,(Eat-Id $p)}
 $look=$behaviorModel.LookAtOrder
 return [ordered]@{state=(Read-Field $eater 'm_stateMachine').CurrentState;importance=$eater.ImportanceLevel;random=(Read-Field $eater 'm_random').State;current=(Eat-Id (Read-Field $eater 'm_pickable'));cache=$cache;satiation=$eater.Satiation;next_find=(Read-Field $eater 'm_nextFindPickableTime');next_refresh=(Read-Field $eater 'm_nextPickablesUpdateTime');eat_time=(Read-Field $eater 'm_eatTime');blocked_time=(Read-Field $eater 'm_blockedTime');blocked_count=(Read-Field $eater 'm_blockedCount');destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;max_positions=$behaviorPath.MaxPathfindingPositions;random_movements=$behaviorPath.UseRandomMovements;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;changed=(Read-Field $behaviorPath 'm_destinationChanged');path_next=(Read-Field $behaviorPath 'm_nextUpdateTime');look_at=$(if($null-ne$look){V $look}else{$null});look_random=$behaviorModel.LookRandomOrder;feed=$behaviorModel.FeedOrder;voice_random=(Read-Field $footSounds 'm_random').State;clip_random=(Read-Field $exAudio 'm_random').State;pitch_random=(Read-Field $materialAudio 'm_random').State}
}
if($MetadataOnly){Setup-Eat;Write-Host ('profiles '+$profiles.Count+' blocks '+$foodTypes.Count);return}

# Actual callback/cache/FindPickable calls; registration slots and RNG are observable.
$cacheCourses=@()
foreach($template in @('Cow_Brown','Horse_Bay','Wolf_Gray')){foreach($seed in @(0,1,42,9217)){
 Setup-Eat $template $seed;Behavior-FrameClock 0 ([single](1./30.)) 1
 $events=@();$steps=@(
  @{op='add';id=1;value=19;position=@(.5,65,.5);count=1},@{op='add';id=2;value=177;position=@(2.5,65,.5);count=3},@{op='add';id=3;value=88;position=@(-2.5,65,.5);count=1},
  @{op='add';id=4;value=19;position=@(16.5,65,.5);count=1},@{op='add';id=5;value=19;position=@(16.499,65,.5);count=1},@{op='add';id=6;value=3;position=@(.5,65,.5);count=4},
  @{op='find';time=0},@{op='remove';id=2},@{op='remove';id=1},@{op='add';id=7;value=19;position=@(.5,65,1);count=0},@{op='add';id=8;value=88;position=@(.5,65,1);count=1},@{op='find';time=0},
  @{op='move';id=5;position=@(20.5,65,.5)},@{op='find';time=1},@{op='find';time=1},@{op='find';time=100},@{op='remove';id=7},@{op='add';id=9;value=174;position=@(1.5,65,.5);count=2},@{op='find';time=100}
 )
 foreach($step in $steps){$found=$null;switch($step.op){
  'add' {$null=Add-EatItem $step.id $step.value $step.count $step.position}
  'remove' {Remove-EatItem $step.id}
  'move' {$eatItems[[string]$step.id].Position=Vec3 $step.position[0] $step.position[1] $step.position[2]}
  'find' {Behavior-FrameClock ([double]$step.time) ([single](1./30.)) 1;$found=Eat-Id ($eater.GetType().GetMethod('FindPickable',$flags).Invoke($eater,@($body.Position)))}
 };$events+=,[ordered]@{step=(Ordered-NavCase $step);found=$found;state=(Eat-State)}}
 $cacheCourses+=,[ordered]@{template=$template;seed=$seed;events=$events}
}}
$selectors=@();Setup-Eat 'Cow_Brown' 42
$run=New-ObjectOf 'Game.ComponentRunAwayBehavior';$ch=New-ObjectOf 'Game.ComponentChaseBehavior';$h=New-ObjectOf 'Game.ComponentHerdBehavior'
$parts=@($behaviorWalk,$behaviorLook,$run,$ch,$h,$eater);$list=Read-Field $behaviorSelector 'm_behaviors';$list.Clear();foreach($c in $parts){$list.Add($c)}
foreach($alive in @($false,$true)){Set-Property $footHealth 'Health' ([single]$(if($alive){1}else{0}));foreach($a in 0..4){foreach($b in (($a+1)..5)){foreach($x in @(0,5,10,50,200,250)){foreach($y in @(0,5,10,50,200,250)){
 $levels=@([single]0,[single]0,[single]0,[single]0,[single]0,[single]0);$levels[$a]=[single]$x;$levels[$b]=[single]$y;foreach($i in 0..5){Set-Field $parts[$i] 'm_importanceLevel' $levels[$i]};$behaviorSelector.Update([single](1./30.));$selected=$null;foreach($i in 0..5){if($parts[$i].IsActive){$selected=$i}};$selectors+=,[ordered]@{alive=$alive;levels=$levels;selected=$selected}
}}}}}
$traces=@();$cases=@()
foreach($seed in @(0,1,42,9217)){foreach($name in @('one','stack','deactivate-move','deactivate-eat','stuck','moved','removed','marked','blocked','wrong-food','satiated','clock-delta')){$cases+=,@{name=$name;seed=$seed;template='Cow_Brown';value=19;ticks=720}}}
foreach($case in $cases){
 Setup-Eat $case.template $case.seed
 $body.Position=Vec3 .5 65 .5
 $food=Add-EatItem 1 $(if($case.name-eq'wrong-food'){3}else{$case.value}) $(if($case.name-eq'stack'){5}else{1}) @(.5,65,-.1)
 if($case.name-eq'satiated'){Set-Field $eater 'm_satiation' ([single]1.01)}
 $frames=@();$elapsed=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le$case.ticks;$tick++){
  $clockDt=[single]$(if($case.name-eq'clock-delta'){.025}else{$dt});$elapsed += [double]$clockDt;Behavior-FrameClock ($eatOrigin+$elapsed) $clockDt $tick;Nav-ClearOrders
  $active=$tick-ge3;if($case.name-eq'deactivate-move'-and$tick-ge4){$active=$false};if($case.name-eq'deactivate-eat'-and$tick-ge30){$active=$false};$eater.IsActive=$active
  if($case.name-eq'moved'-and$tick-eq6){$food.Position=Vec3 2 65 -.1}
  if($case.name-eq'blocked'){$food.Position=Vec3 .5 65 -4}
  $remove=$case.name-eq'removed'-and$tick-eq120;if($remove){Remove-EatItem 1}
  $marked=$case.name-eq'marked'-and$tick-eq120;if($marked){$food.ToRemove=$true;$food.Count=0}
  $stuck=$case.name-eq'stuck'-and$tick-eq10;Set-Property $behaviorPath 'IsStuck' $stuck
  $clear=$tick-eq5-or($case.name-eq'blocked'-and$tick%100-eq20);if($clear){$behaviorPath.SetDestination($null,[single]0,[single]0,0,$false,$false,$false,$null)}
  $behaviorModel.FeedOrder=$false;$behaviorModel.LookRandomOrder=$false;$behaviorModel.LookAtOrder=$null
  Set-Property $body 'StandingOnValue' ([Nullable[int]]3)
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $beforeCount=$food.Count;$beforeRemoved=$food.ToRemove
  $event=$clock.PeriodicGameTimeEvent(.25,[double]($eater.GetHashCode()%100)*.01)
  $eater.Update($dt)
  $sounds=@();foreach($sound in (Queued-Sounds)){$sounds+=,[ordered]@{name=$sound.name;volume=$sound.volume;pitch=$sound.pitch;pan=$sound.pan}}
  $last=Read-Field $footSounds 'm_lastSoundTime';$state=Eat-State
  $state['next_find_absolute']=$state.next_find;$state['next_refresh_absolute']=$state.next_refresh
  foreach($k in @('next_find','next_refresh')){if($state[$k]-gt0){$state[$k]-=$eatOrigin}}
  $frames+=,[ordered]@{tick=$tick;dt=$dt;clock_dt=$clockDt;time=$clock.GameTime;elapsed=$elapsed;active=$active;periodic=$event;stuck=$stuck;clear=$clear;remove=$remove;marked=$marked;position=(V $body.Position);eye=(V $behaviorModel.EyePosition);food_position=(V $food.Position);before_count=$beforeCount;before_removed=$beforeRemoved;after_count=$food.Count;after_removed=$food.ToRemove;state=$state;last_sound_time=$last;last_sound_elapsed=$(if($last-ge$eatOrigin){$last-$eatOrigin}else{$null});sounds=$sounds}
 }
 $traces+=,[ordered]@{name=$case.name;seed=$case.seed;template=$case.template;initial_satiation=$(if($case.name-eq'satiated'){[single]1.01}else{[single]0});item_value=$(if($case.name-eq'wrong-food'){3}else{$case.value});frames=$frames};Write-Host "Executed actual eating $($case.name) seed$($case.seed)"
}
# Real path/pilot/locomotion/body/model flow; no declared arrivals or moved body positions.
$coupled=@()
foreach($template in @('Cow_Brown','Horse_Bay','Wolf_Gray')){foreach($distance in @(.6,5.)){
 Setup-Eat $template 42;$body.Position=Vec3 .5 65 .5
 $food=Add-EatItem 1 $(if($template-eq'Wolf_Gray'){88}elseif($template-eq'Horse_Bay'){177}else{19}) 1 @(.5,65,([single](.5-$distance)))
 $frames=@();$dt=[single](1./30.);$elapsed=[double]0
 $selected=Read-Field $behaviorSelector 'm_behaviors';$selected.Clear();$selected.Add($eater)
 for($tick=1;$tick-le900;$tick++){
  $elapsed += [double]$dt;Behavior-FrameClock ($eatOrigin+$elapsed) $dt $tick;Nav-ClearOrders
  if($food.ToRemove-and(Read-Field $eatSub 'm_pickables').Contains($food)){Remove-EatItem 1}
  $behaviorSelector.Update($dt);$eater.Update($dt);$behaviorPath.Update($dt);$navPilot.Update($dt);$navJump.Update($dt);$footLocomotion.Update($dt);$body.Update($dt);$behaviorModel.Update($dt)
  $frames+=,[ordered]@{tick=$tick;elapsed=$elapsed;position=(V $body.Position);eye=(V $behaviorModel.EyePosition);count=$food.Count;removed=$food.ToRemove;state=(Eat-State)}
 }
 $coupled+=,[ordered]@{template=$template;distance=$distance;frames=$frames};Write-Host "Executed original coupled eating $template distance$distance"
}}
$doc=[ordered]@{format='EATING24/1';assemblies=$hashes;scope='Unmodified original food metadata, actual SubsystemPickables.AddPickable callbacks, original removal callback and FindPickable/cache; Eat.Update with declared activation/path/food feedback, plus separate actual selector/path/pilot/locomotion/body/model coupled courses with next-frame original removal callback for depleted items. Ordinary original components allocated at hash%100=0 for a reproducible original periodic phase; no source method patched, no device/render claim.';metadata=$metadata;cache=$cacheCourses;selector=$selectors;traces=$traces;coupled=$coupled}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 42 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;food_types=$foodTypes.Count;selector=$selectors.Count;cache_courses=$cacheCourses.Count;cache_events=($cacheCourses|ForEach-Object{$_.events.Count}|Measure-Object -Sum).Sum;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;coupled=$coupled.Count;coupled_frames=($coupled|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
