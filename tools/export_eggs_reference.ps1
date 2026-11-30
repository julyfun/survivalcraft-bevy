[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/eggs-reference'),[switch]$MetadataOnly)
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_chase_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$profiles=[ordered]@{};$types=@();$throwables=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){if($v.ContainsKey('LayEggBehavior')){$profiles[$v.DatabaseObject.Name]=[single]$v['LayEggBehavior']['LayFrequency']}}
foreach($e in $blocks[118].EggTypes){$types+=,[ordered]@{index=$e.EggTypeIndex;template=$e.TemplateName;show=$e.ShowEgg;nutrition=[single]$e.NutritionalValue}}
foreach($i in 0..1023){$b=$blocks[$i];if($b.Behaviors.Contains('ThrowableBlockBehavior')){$throwables[[string]$i]=[ordered]@{speed=[single]$b.ProjectileSpeed;spear=$game.GetType('Game.SpearBlock').IsAssignableFrom($b.GetType())}}}
$metadata=[ordered]@{profiles=$profiles;types=$types}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'metadata.json'),(ConvertTo-Json -InputObject $metadata -Depth 10 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'throwables.json'),(ConvertTo-Json -InputObject $throwables -Depth 10 -Compress))
if($MetadataOnly){Write-Host "Lay profiles $($profiles.Count), types $($types.Count), throwable families $($throwables.Count)";return}
function Setup-Laying([string]$template,[int]$seed){
 Setup-Behavior $template $seed;Set-Field $entity 'm_valuesDictionary' $navValues
 $script:layItems=New-ObjectOf 'Game.SubsystemPickables';(Read-Field $exSub.Project 'm_subsystems').Add($layItems);Set-Field $layItems 'm_project' $exSub.Project;Set-Field $layItems 'm_subsystemGameInfo' $navInfo
 $script:lay=New-ObjectOf 'Game.ComponentLayEggBehavior';(Read-Field $entity 'm_components').Add($lay);Set-Field $lay 'm_entity' $entity
 Set-Field $lay 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)));Nav-Load $lay $navValues['LayEggBehavior']
}
function Laying-State {
 return [ordered]@{phase=(Read-Field $lay 'm_stateMachine').CurrentState;importance=$lay.ImportanceLevel;random=(Read-Field $lay 'm_random').State;dt=(Read-Field $lay 'm_dt');time=(Read-Field $lay 'm_layTime');destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;max_positions=$behaviorPath.MaxPathfindingPositions;random_movements=$behaviorPath.UseRandomMovements;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;changed=(Read-Field $behaviorPath 'm_destinationChanged');next=(Read-Field $behaviorPath 'm_nextUpdateTime')}
}
$loads=@()
foreach($template in $profiles.Keys){Setup-Laying $template 42;$e=Read-Field $lay 'm_eggType';$loads+=,[ordered]@{template=$template;frequency=(Read-Field $lay 'm_layFrequency');egg=$(if($null-ne$e){$e.EggTypeIndex}else{$null});state=(Laying-State)}}
Setup-Laying 'Ostrich' 42
$components=@($behaviorWalk,$behaviorLook,(New-ObjectOf 'Game.ComponentRunAwayBehavior'),(New-ObjectOf 'Game.ComponentChaseBehavior'),(New-ObjectOf 'Game.ComponentHerdBehavior'),(New-ObjectOf 'Game.ComponentEatPickableBehavior'),(New-ObjectOf 'Game.ComponentRandomFeedBehavior'),$lay)
$list=Read-Field $behaviorSelector 'm_behaviors';$list.Clear();foreach($c in $components){$list.Add($c)}
$selector=@();$weights=@([single]0,[single]1,[single]3,[single]5,[single]10,[single]200)
foreach($alive in @($false,$true)){Set-Property $footHealth 'Health' ([single]$(if($alive){1}else{0}))
 foreach($i in 0..6){foreach($j in ($i+1)..7){foreach($a in $weights){foreach($b in $weights){
  $levels=@([single]0,[single]0,[single]0,[single]0,[single]0,[single]0,[single]0,[single]0);$levels[$i]=$a;$levels[$j]=$b
  foreach($k in 0..7){Set-Field $components[$k] 'm_importanceLevel' $levels[$k]};$behaviorSelector.Update([single](1./30.));$index=$null;foreach($k in 0..7){if($components[$k].IsActive){$index=$k}}
  $selector+=,[ordered]@{alive=$alive;levels=$levels;selected=$index}
 }}}}
}
$traces=@()
foreach($template in @('Ostrich','Cassowary','FlightlessBird')){foreach($seed in @(0,1,42,9217)){foreach($name in @('inactive','active','deactivate-move','deactivate-lay','stuck','airborne','land-late','clock-delta','heights')){
 Setup-Laying $template $seed
 if($name-eq'heights'){foreach($x in -15..15){foreach($z in -15..15){$exTerrain.SetTopHeight($x,$z,(64+([Math]::Abs($x)*3+[Math]::Abs($z))%5))}}}
 $frames=@();$elapsed=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le240;$tick++){
  $clockDt=[single]$(if($name-eq'clock-delta'){.025}else{$dt});$elapsed += [double]$clockDt;Behavior-FrameClock (100.+$elapsed) $clockDt $tick;Set-Property $navInfo 'TotalElapsedGameTime' $clock.GameTime
  $active=$tick-ge2-and$name-ne'inactive';if(($name-eq'deactivate-move'-and$tick-eq5)-or($name-eq'deactivate-lay'-and$tick-eq40)){$active=$false};$lay.IsActive=$active
  $clear=$tick-eq8-or($name-eq'stuck'-and$tick-eq60);if($clear){$behaviorPath.SetDestination($null,[single]0,[single]0,0,$false,$false,$false,$null)}
  $stuck=$name-eq'stuck'-and$tick-ge10-and$tick-lt60;Set-Property $behaviorPath 'IsStuck' $stuck
  $standing=$name-ne'airborne'-and!($name-eq'land-late'-and$tick-lt120);Set-Property $body 'StandingOnValue' $(if($standing){[Nullable[int]]3}else{$null})
  $rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromYawPitchRoll',[type[]]@([single],[single],[single])).Invoke($null,@([single]0.6,[single]0.15,[single]-0.08));$body.Rotation=$rotation
  $look=Vec2 ([single](.2*[Math]::Sin($tick*.1))) ([single](-.1*[Math]::Cos($tick*.05)));Set-Property $footLocomotion 'LookAngles' $look;Set-Property $footLocomotion 'LookOrder' (Vec2 0 0)
  (Read-Field $layItems 'm_pickables').Clear();(Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $lay.Update($dt)
  $items=@();foreach($p in $layItems.Pickables){$items+=,[ordered]@{value=$p.Value;count=$p.Count;position=(V $p.Position);velocity=(V $p.Velocity);creation_time=$p.CreationTime}}
  $sounds=@();foreach($s in (Queued-Sounds)){$sounds+=,[ordered]@{name=$s.name;volume=$s.volume;pitch=$s.pitch;pan=$s.pan;at=$s.at}}
  $m=$body.Matrix;$b=$body.BoundingBox;$order=$footLocomotion.LookOrder
  $frames+=,[ordered]@{tick=$tick;dt=$dt;clock_dt=$clockDt;clock=$clock.GameTime;active=$active;clear=$clear;stuck=$stuck;standing=$standing;position=(V $body.Position);forward=(V $m.Forward);up=(V $m.Up);right=(V $m.Right);bounds=@((V $b.Min),(V $b.Max));look=@($look.X,$look.Y);look_order=@($order.X,$order.Y);state=(Laying-State);items=$items;sounds=$sounds}
 }
 $traces+=,[ordered]@{template=$template;seed=$seed;name=$name;frames=$frames};Write-Host "Executed original laying $template $name seed$seed"
}}}
# Unmodified egg collision/CreateEntity/Body.Load/Spawn.Load/AddEntity; downstream entity
# declaration contains only original Body and Spawn components, not full creature AI.
Setup-Behavior 'Ostrich' 42;$project=$exSub.Project
Set-Field $project 'm_gameDatabase' ($game.GetType('Game.DatabaseManager').GetProperty('GameDatabase').GetValue($null));$field=$project.GetType().GetField('m_entities',$flags);Set-Field $project 'm_entities' ([Activator]::CreateInstance($field.FieldType))
$subs=Read-Field $project 'm_subsystems'
foreach($type in @('Game.SubsystemMovingBlocks','Game.SubsystemParticles','Game.SubsystemBlockBehaviors','Game.SubsystemWaterBlockBehavior')){if(!@($subs|Where-Object{$_.GetType().FullName-eq$type}).Count){$o=New-ObjectOf $type;$subs.Add($o);Set-Field $o 'm_project' $project}}
$spawnSub=New-ObjectOf 'Game.SubsystemCreatureSpawn';$subs.Add($spawnSub);Set-Field $spawnSub 'm_project' $project
$hatch=New-ObjectOf 'Game.SubsystemEggBlockBehavior';$subs.Add($hatch);Set-Field $hatch 'm_project' $project;$loadArgs=[object[]]::new(1);$loadArgs[0]=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$hatch.GetType().GetMethod('Load',$flags).Invoke($hatch,$loadArgs)|Out-Null
$dict=$game.GetType('Game.DatabaseManager').GetField('m_valueDictionaries',$sf).GetValue($null)
foreach($t in $types){$vd=$dict[$t.template];$v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v.DatabaseObject=$vd.DatabaseObject;$v['Body']=$vd['Body'];$v['Spawn']=$vd['Spawn'];$dict[$t.template]=$v}
$hits=@();$creatures=Read-Field $spawnSub 'm_creatures'
foreach($t in $types){foreach($mode in @(0,1,2,3,4)){foreach($flagsData in @(0,1,2,3)){foreach($count in @(0,44,45)){foreach($seed in @(0,42)){
 foreach($e in @($project.Entities)){$project.RemoveEntity($e,$false)}
 $creatures.Clear();for($i=0;$i-lt$count;$i++){$creatures.Add((New-ObjectOf 'Game.ComponentCreature'),$true)}
 $navInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode)
 $random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed));Set-Field $hatch 'm_random' $random;$before=$random.State
 $p=New-ObjectOf 'Game.Projectile';$p.Value=118-bor((($t.index-shl4)-bor$flagsData)-shl14);$p.Position=Vec3 3.5 65 -6.5
 $ok=$hatch.OnHitAsProjectile($null,$null,$p);$added=@()
 foreach($e in $project.Entities){$b=$e.FindComponent($game.GetType('Game.ComponentBody'),$null,$true);$sp=$e.FindComponent($game.GetType('Game.ComponentSpawn'),$null,$true);$q=$b.Rotation;$added+=,[ordered]@{template=$e.ValuesDictionary.DatabaseObject.Name;position=(V $b.Position);rotation=@($q.X,$q.Y,$q.Z,$q.W);duration=$sp.SpawnDuration}}
 $hits+=,[ordered]@{value=$p.Value;mode=$mode;count=$count;seed=$seed;before=$before;after=$random.State;result=$ok;position=(V $p.Position);added=$added}
}}}};Write-Host "Executed original egg collision $($t.template)"}
$doc=[ordered]@{format='EGGS24/1';assemblies=$hashes;metadata=$metadata;scope='Original Load/Update/state closures/AddPickable/PlaySound with declared activation, path/standing feedback and look. Egg collision runs original method/CreateEntity/Body+Spawn loads with a declared reduced downstream entity template (Body and Spawn only), seeded creature count; no method patched. Full entities/physics/network are separately verified in production Runtime.';loads=$loads;selector=$selector;traces=$traces;hits=$hits}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 36 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;types=$types.Count;throwables=$throwables.Count;loads=$loads.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;hits=$hits.Count;selector=$selector.Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
