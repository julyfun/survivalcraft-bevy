[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/herding-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_chase_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$profiles=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$v.ContainsKey('HerdBehavior')){continue};$h=$v['HerdBehavior'];$profiles[$v.DatabaseObject.Name]=[ordered]@{name=[string]$h['HerdName'];range=[single]$h['HerdingRange']}
}
function Setup-Herd([int]$seed=42,[string]$group='BrownCattle',[single]$range=40){
 Setup-Chase @{template='Cow_Brown';seed=$seed;mode=1;sky=1;target=@(.5,65,12.5)}
 $script:herdSpawn=New-ObjectOf 'Game.SubsystemCreatureSpawn';(Read-Field $exSub.Project 'm_subsystems').Add($herdSpawn);Set-Field $herdSpawn 'm_project' $exSub.Project
 $script:herd=New-ObjectOf 'Game.ComponentHerdBehavior';(Read-Field $entity 'm_components').Add($herd);Set-Field $herd 'm_entity' $entity
 $v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v['HerdName']=$group;$v['HerdingRange']=$range;$v['AutoNearbyCreaturesHelp']=$false;Nav-Load $herd $v
 Set-Field $herd 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 (Read-Field $herdSpawn 'm_creatures').Add($footCreature,$false)
 $script:herdOrigin=100.+[double]([single]($herd.GetHashCode()%256)/[single]256)
}
function Add-HerdMember($pos,$group,[single]$health=1){
 $c=New-Blank 'Game.ComponentCreature';$b=New-ObjectOf 'Game.ComponentBody';$life=New-Blank 'Game.ComponentHealth';$parts=@($c,$b,$life);$h=$null
 if($null-ne$group){$h=New-ObjectOf 'Game.ComponentHerdBehavior';Set-Property $h 'HerdName' ([string]$group);$parts+=,$h}
 $ce=Combat-Entity $exSub.Project $parts;Set-Property $c 'ComponentBody' $b;Set-Property $c 'ComponentHealth' $life;Set-Property $life 'Health' $health;$b.Position=Vec3 $pos[0] $pos[1] $pos[2]
 (Read-Field $herdSpawn 'm_creatures').Add($c,$false)
 return ,$c
}
$centers=@()
foreach($range in @(0,16,32,40)){foreach($group in @('','BrownCattle')){foreach($alive in @($false,$true)){foreach($base in @(@(.5,65,.5),@(-1200.25,89.5,912.75))){
 Setup-Herd 42 $group ([single]$range);$body.Position=Vec3 $base[0] $base[1] $base[2];Set-Property $footHealth 'Health' ([single]$(if($alive){1}else{0}))
 $members=@([ordered]@{position=(V $body.Position);group=$group;health=$footHealth.Health})
 foreach($q in @(@{delta=@(($range-.001),0,0);group=$group;health=1},@{delta=@($range,0,0);group=$group;health=1},@{delta=@(0,$range,0);group=$group;health=1},@{delta=@(-1,0,0);group='Other';health=1},@{delta=@(0,0,1);group=$null;health=1},@{delta=@(1,1,1);group=$group;health=0},@{delta=@(-1,1,-1);group=$group;health=-1},@{delta=@(-3,-2,1);group=$group;health=.01})){
  $pos=@([single]($base[0]+$q.delta[0]),[single]($base[1]+$q.delta[1]),[single]($base[2]+$q.delta[2]));$null=Add-HerdMember $pos $q.group ([single]$q.health);$members+=,[ordered]@{position=$pos;group=$q.group;health=[single]$q.health}
 }
 $center=$herd.FindHerdCenter();$centers+=,[ordered]@{group=$group;range=[single]$range;position=(V $body.Position);members=$members;center=$(if($null-ne$center){V $center}else{$null})}
}}}}
# Ordered single-precision cancellation, not a double-precision aggregate.
foreach($order in @(@(16777216.,1.,-16777216.),@(16777216.,-16777216.,1.),@(1.,16777216.,-16777216.))){
 Setup-Herd 42 'BrownCattle' ([single]100000000);$body.Position=Vec3 0 0 0;Set-Property $footHealth 'Health' ([single]0);$members=@()
 foreach($x in $order){$pos=@([single]$x,[single]0,[single]0);$null=Add-HerdMember $pos 'BrownCattle' 1;$members+=,[ordered]@{position=$pos;group='BrownCattle';health=[single]1}}
 $center=$herd.FindHerdCenter();$centers+=,[ordered]@{group='BrownCattle';range=[single]100000000;position=@(0,0,0);members=$members;center=(V $center)}
}
$periodic=@();Setup-Herd
foreach($phase in 0..255){$flagsOut=@();$dt=[single](1./30.);foreach($t in @(-1.,-.0000001,0.,.0000001,.03125,.5,.9999999,1.,1.0000001,2.,100.,100.9999999)){
 Behavior-FrameClock ([double]$t) $dt 1;$flagsOut+=,[bool]$clock.PeriodicGameTimeEvent(1.,[double]([single]$phase/[single]256))
};$periodic+=,[ordered]@{phase=$phase;dt=$dt;flags=$flagsOut}}
$selector=@();$weights=@([single]0,[single]1,[single]3,[single]50,[single]200,[single]250)
$run=New-ObjectOf 'Game.ComponentRunAwayBehavior';$sel=Read-Field $behaviorSelector 'm_behaviors';$sel.Clear();foreach($c in @($behaviorWalk,$behaviorLook,$run,$chase,$herd)){$sel.Add($c)}
foreach($alive in @($false,$true)){Set-Property $footHealth 'Health' ([single]$(if($alive){1}else{0}));foreach($code in 0..7775){
 $n=$code;$levels=@();foreach($c in @($behaviorWalk,$behaviorLook,$run,$chase,$herd)){$v=$weights[$n%6];$n=[int][Math]::Floor($n/6);Set-Field $c 'm_importanceLevel' $v;$levels+=,$v}
 $behaviorSelector.Update([single](1./30.));$active=@($behaviorWalk,$behaviorLook,$run,$chase,$herd)|ForEach-Object{$_.IsActive};$index=$null;foreach($i in 0..4){if($active[$i]){$index=$i}}
 $selector+=,[ordered]@{alive=$alive;levels=$levels;selected=$index}
}}
$traces=@();$cases=@()
foreach($d in @(5.,6.,6.0001,10.,10.0001,12.,12.0001,16.,16.0001,20.,20.0001,25.)){$cases+=,@{name=('threshold-'+$d);seed=42;distance=$d;ticks=120}}
foreach($seed in @(0,1,42,9217)){foreach($name in @('stuck','arrival','deactivate','center-moves','empty-group','center-removed')){$cases+=,@{name=$name;seed=$seed;distance=25.;ticks=300}}}
foreach($case in $cases){
 Setup-Herd ([int]$case.seed) 'BrownCattle' ([single]1000)
 $member=Add-HerdMember @([single](.5+2*$case.distance),[single]65,[single]0.5) 'BrownCattle' 1
 $frames=@();$relative=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le$case.ticks;$tick++){
  $relative += [double]$dt;Behavior-FrameClock ($herdOrigin+$relative) $dt $tick;Nav-ClearOrders
  $active=$tick-ge32;if($case.name-eq'deactivate'-and$tick-ge70){$active=$false};$herd.IsActive=$active
  if($case.name-eq'center-moves'-and$tick-eq70){$member.ComponentBody.Position=Vec3 4.5 65 .5}
  if($case.name-eq'empty-group'-and$tick-eq70){Set-Property $herd 'HerdName' ''}
  if($case.name-eq'center-removed'-and$tick-eq70){Set-Property $member.ComponentHealth 'Health' ([single]0)}
  $stuck=$case.name-eq'stuck'-and$tick-eq80;Set-Property $behaviorPath 'IsStuck' $stuck
  $clear=$case.name-eq'arrival'-and$tick-eq80;if($clear){$behaviorPath.SetDestination($null,[single]0,[single]0,0,$false,$false,$false,$null)}
  $angles=Vec2 ([single](.2*[Math]::Sin($tick*.1))) ([single](-.1*[Math]::Cos($tick*.05)));Set-Property $footLocomotion 'LookAngles' $angles
  $center=$herd.FindHerdCenter();$event=$clock.PeriodicGameTimeEvent(1.,[double]([single]($herd.GetHashCode()%256)/[single]256))
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $herd.Update($dt)
  $sounds=@();foreach($sound in (Queued-Sounds)){$sounds+=,[ordered]@{name=$sound.name;volume=$sound.volume;pitch=$sound.pitch;pan=$sound.pan}}
  $last=Read-Field $footSounds 'm_lastSoundTime';$look=Read-Field $herd 'm_look'
  $frames+=,[ordered]@{tick=$tick;dt=$dt;elapsed=$relative;active=$active;periodic=$event;center=$(if($null-ne$center){V $center}else{$null});look_angles=@($angles.X,$angles.Y);stuck=$stuck;clear=$clear;state=(Read-Field $herd 'm_stateMachine').CurrentState;importance=$herd.ImportanceLevel;random=(Read-Field $herd 'm_random').State;look=@($look.X,$look.Y);look_order=@($footLocomotion.LookOrder.X,$footLocomotion.LookOrder.Y);destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;max_positions=$behaviorPath.MaxPathfindingPositions;random_movements=$behaviorPath.UseRandomMovements;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;changed=(Read-Field $behaviorPath 'm_destinationChanged');next=(Read-Field $behaviorPath 'm_nextUpdateTime');voice_random=(Read-Field $footSounds 'm_random').State;clip_random=(Read-Field $exAudio 'm_random').State;last_sound_elapsed=$(if($last-ge$herdOrigin){$last-$herdOrigin}else{$null});sounds=$sounds}
 }
 $traces+=,[ordered]@{name=$case.name;seed=$case.seed;position=(V $body.Position);frames=$frames};Write-Host "Executed actual herd Update $($case.name) seed$($case.seed)"
}
$doc=[ordered]@{format='HERDING24/1';assemblies=$hashes;scope='Unmodified original inherited herd metadata, FindHerdCenter, periodic clock, real selector and Herd.Update/state closures with real Pathfinding.SetDestination and creature idle sounds. Declared activation, positions, path feedback and look angles. For reproducibility, each trace clock origin is aligned to its real component hash phase, omitted absolute origin; periodic flags/relative elapsed and sound names/volume/pitch/RNG are recorded. No method patched; no full physics/AI or device-render claim from these kernel traces.';profiles=$profiles;centers=$centers;periodic=$periodic;selector=$selector;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 36 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;centers=$centers.Count;periodic=($periodic.Count*12);selector=$selector.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
