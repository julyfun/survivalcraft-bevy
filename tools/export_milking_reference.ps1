[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/milking-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_chase_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
# Declared fresh-game setting from original SettingsManager.Initialize (no user settings I/O).
$game.GetType('Game.SettingsManager').GetProperty('CreativeReach',$sf).SetValue($null,[single]7.5)
$profiles=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$v.ContainsKey('CreatureSounds')){continue}
 $u=$null;$h=$null;if($v.ContainsKey('Udder')){$u=$v['Udder']};if($v.ContainsKey('HerdBehavior')){$h=$v['HerdBehavior']}
 $profiles[$v.DatabaseObject.Name]=[ordered]@{udder=$(if($null-ne$u){[ordered]@{regeneration=[single]$u['MilkRegenerationTime'];last=[double]$u['LastMilkingTime']}}else{$null});herd=$(if($null-ne$h){[ordered]@{name=[string]$h['HerdName'];auto_help=[bool]$h['AutoNearbyCreaturesHelp']}}else{$null})}
}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(($v.ContainsKey('Udder')-or$v.ContainsKey('HerdBehavior'))-and!$profiles.Contains($v.DatabaseObject.Name)){throw "Uncaptured udder/herd entity: $($v.DatabaseObject.Name)"}
}
if($profiles['Cow_Black'].udder.regeneration-ne720-or$profiles['Cow_Brown'].udder.regeneration-ne900){throw 'Inherited milk profile mismatch'}
$traces=@()
foreach($name in @('Cow_Black','Cow_Brown')){
 Setup-Chase @{template=$name;seed=42;mode=2;sky=1;target=@(.5,65,3.5)}
 foreach($initial in @([double]-1,[double]-.5,[BitConverter]::Int64BitsToDouble([long]::MinValue),[double]0,[double]50,[double]1000)){
  $udder=New-ObjectOf 'Game.ComponentUdder';Set-Field $udder 'm_entity' $entity
  $v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v['MilkRegenerationTime']=[single]$profiles[$name].udder.regeneration;$v['LastMilkingTime']=[double]$initial;Nav-Load $udder $v
  $regen=[double]$profiles[$name].udder.regeneration;$frames=@();Set-Field $footSounds 'm_lastSoundTime' ([double]-1000)
  foreach($step in @(
   @(0,$false),@(0,$true),@(.25,$true),@(($regen-0.0000001),$false),@($regen,$false),@($regen,$true),@(($regen+.25),$true),@((2*$regen-0.0000001),$false),@((2*$regen),$true),@((3*$regen),$false),@((3*$regen),$true),@(-2,$false))){
   $time=[double]$step[0];Set-Property $navInfo 'TotalElapsedGameTime' $time;Behavior-FrameClock $time ([single](1./30.)) 1;(Read-Field $exAudio 'm_queuedSounds').Clear()
   $before=$udder.HasMilk;$success=if($step[1]){$udder.Milk($null)}else{$null};$saved=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$udder.GetType().GetMethod('Save',$flags).Invoke($udder,@($saved,$null))|Out-Null
   $fresh=New-ObjectOf 'Game.ComponentUdder';Set-Field $fresh 'm_entity' $entity;$restore=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$restore['MilkRegenerationTime']=[single]$regen;$restore['LastMilkingTime']=[double]$saved['LastMilkingTime'];Nav-Load $fresh $restore
   $frames+=,[ordered]@{time=$time;attempt=[bool]$step[1];before=$before;success=$success;after=$udder.HasMilk;last=[double]$saved['LastMilkingTime'];last_bits=[BitConverter]::DoubleToInt64Bits([double]$saved['LastMilkingTime']);reload=$fresh.HasMilk;sounds=(Queued-Sounds)}
  }
  $traces+=,[ordered]@{template=$name;regeneration=$regen;initial=$initial;initial_bits=[BitConverter]::DoubleToInt64Bits($initial);frames=$frames}
 }
}
# Actual CallNearbyCreaturesHelp and Milk(non-null miner), with explicit body/component contexts.
$herds=@()
foreach($empty in @($false,$true)){foreach($milk in @($false,$true)){foreach($full in @($false,$true)){
 Setup-Chase @{template='Cow_Brown';seed=42;mode=2;sky=1;target=@(20.5,65,3.5)}
 $spawn=New-ObjectOf 'Game.SubsystemCreatureSpawn';$caller=New-ObjectOf 'Game.ComponentHerdBehavior';Set-Field $caller 'm_entity' $entity;(Read-Field $entity 'm_components').Add($caller);Set-Field $caller 'm_subsystemCreatureSpawn' $spawn
 $group=if($empty){''}else{'BrownCattle'};Set-Property $caller 'HerdName' $group
 $milker=New-ObjectOf 'Game.ComponentMiner';Set-Property $milker 'ComponentCreature' $chaseTarget
 $udder=New-ObjectOf 'Game.ComponentUdder';Set-Field $udder 'm_entity' $entity;(Read-Field $entity 'm_components').Add($udder)
 $v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v['MilkRegenerationTime']=[single]900;$v['LastMilkingTime']=[double]$(if($full){-1}else{0});Nav-Load $udder $v
 Set-Property $navInfo 'TotalElapsedGameTime' ([double]100);Behavior-FrameClock 100 ([single](1./30.)) 1
 $candidates=@();$nodes=@()
 foreach($q in @(
  @{name='inside';delta=@(15.999,0,0);herd=$group;auto=$true;chase=$true;busy=$false;health=1},
  @{name='boundary';delta=@(16,0,0);herd=$group;auto=$true;chase=$true;busy=$false;health=1},
  @{name='above';delta=@(0,16,0);herd=$group;auto=$true;chase=$true;busy=$false;health=1},
  @{name='diagonal';delta=@(9,9,9);herd=$group;auto=$true;chase=$true;busy=$false;health=1},
  @{name='near-caller-far-target';absolute=@(.5,65,.5);herd=$group;auto=$true;chase=$true;busy=$false;health=1},
  @{name='wrong-herd';delta=@(1,0,0);herd='Different';auto=$true;chase=$true;busy=$false;health=1},
  @{name='opt-out';delta=@(1,0,0);herd=$group;auto=$false;chase=$true;busy=$false;health=1},
  @{name='no-chase';delta=@(1,0,0);herd=$group;auto=$true;chase=$false;busy=$false;health=1},
  @{name='already-target';delta=@(1,0,0);herd=$group;auto=$true;chase=$true;busy=$true;health=1},
  @{name='dead-component';delta=@(1,0,0);herd=$group;auto=$true;chase=$true;busy=$false;health=0}
 )){
  $creature=New-Blank 'Game.ComponentCreature';$b=New-ObjectOf 'Game.ComponentBody';$health=New-Blank 'Game.ComponentHealth';$h=New-ObjectOf 'Game.ComponentHerdBehavior';$ch=if($q.chase){New-ObjectOf 'Game.ComponentChaseBehavior'}else{$null}
  $parts=@($creature,$b,$health,$h);if($ch){$parts+=,$ch};$ce=Combat-Entity $exSub.Project $parts
  $pos=if($q.ContainsKey('absolute')){Vec3 $q.absolute[0] $q.absolute[1] $q.absolute[2]}else{$chaseTargetBody.Position+(Vec3 $q.delta[0] $q.delta[1] $q.delta[2])};$b.Position=$pos
  Set-Property $creature 'ComponentBody' $b;Set-Property $creature 'ComponentHealth' $health;Set-Property $health 'Health' ([single]$q.health);Set-Property $h 'HerdName' ([string]$q.herd);Set-Field $h 'm_autoNearbyCreaturesHelp' ([bool]$q.auto)
  if($q.busy){$ch.Attack($footCreature,[single]4,[single]5,$false)}
  (Read-Field $spawn 'm_creatures').Add($creature,$false);$nodes+=,$ch
  $candidates+=,[ordered]@{name=$q.name;position=(V $pos);group=$q.herd;auto=[bool]$q.auto;has_chase=[bool]$q.chase;busy=[bool]$q.busy;health=[single]$q.health}
 }
 $success=if($milk){$udder.Milk($milker)}else{$caller.CallNearbyCreaturesHelp($chaseTarget,[single]20,[single]30,$false);$null}
 $results=@();foreach($ch in $nodes){$results+=,$(if($null-eq$ch){$null}else{[ordered]@{target=if($ch.Target-eq$chaseTarget){'milker'}elseif($null-ne$ch.Target){'existing'}else{$null};range=(Read-Field $ch 'm_range');time=(Read-Field $ch 'm_chaseTime');persistent=(Read-Field $ch 'm_isPersistent');importance=$ch.ImportanceLevel}})}
 $herds+=,[ordered]@{group=$group;milk=$milk;full=$full;success=$success;target_position=(V $chaseTargetBody.Position);caller_position=(V $body.Position);candidates=$candidates;results=$results}
}}}

$uses=@()
foreach($creative in @($false,$true)){foreach($name in @('Cow_Black','Cow_Brown','Bull_Brown')){foreach($context in @('ready','dry','stone','water','other-body','far','dead')){foreach($data in @(0,37)){foreach($itemId in @(90,110,245,251,252)){
 if($itemId-ne90-and$context-ne'ready'){continue}
 Setup-Chase @{template=$name;seed=42;mode=$(if($creative){0}else{2});sky=1;target=@(.5,65,3.5)}
 $body.Position=Vec3 .5 65 $(if($context-eq'far'){-3.5}else{.5});Set-Property $footHealth 'Health' ([single]$(if($context-eq'dead'){0}else{1}))
 $udder=$null
 if($profiles[$name].udder){$udder=New-ObjectOf 'Game.ComponentUdder';(Read-Field $entity 'm_components').Add($udder);Set-Field $udder 'm_entity' $entity;$v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v['MilkRegenerationTime']=[single]$profiles[$name].udder.regeneration;$v['LastMilkingTime']=[double]$(if($context-eq'dry'){100}else{-1});Nav-Load $udder $v}
 Set-Property $navInfo 'TotalElapsedGameTime' ([double]100);Behavior-FrameClock 100 ([single](1./30.)) 1
 $inv=New-ObjectOf $(if($creative){'Game.ComponentCreativeInventory'}else{'Game.ComponentInventory'});(Read-Field $chaseTargetEntity 'm_components').Add($inv);Set-Field $inv 'm_entity' $chaseTargetEntity
 $slots=Read-Field $inv 'm_slots';if($creative){Set-Property $inv 'OpenSlotsCount' ([int]26);foreach($j in 0..25){$slots.Add(0)}}else{$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic);foreach($j in 0..25){$slots.Add([Activator]::CreateInstance($slotType))}}
 $item=[int]($itemId-bor($data-shl14));$inv.AddSlotItems(0,$item,1);$inv.ActiveSlotIndex=0
 $miner=New-ObjectOf 'Game.ComponentMiner';(Read-Field $chaseTargetEntity 'm_components').Add($miner);Set-Field $miner 'm_entity' $chaseTargetEntity;Set-Property $miner 'ComponentCreature' $chaseTarget;Set-Property $miner 'Inventory' $inv
 foreach($q in @(@('m_subsystemGameInfo',$navInfo),@('m_subsystemTerrain',$exSub),@('m_subsystemBodies',$navBodies),@('m_subsystemMovingBlocks',(New-ObjectOf 'Game.SubsystemMovingBlocks')))){Set-Field $miner $q[0] $q[1]}
 $eye=Vec3 .5 66.54875 3.5;Set-Field $chaseTargetModel 'm_eyePosition' $eye
 if($context-in@('stone','water')){$exTerrain.SetCellValueFast(0,66,2,$(if($context-eq'stone'){3}else{18}))}
 if($context-eq'other-body'){
  $other=New-Blank 'Game.ComponentCreature';$otherBody=New-ObjectOf 'Game.ComponentBody';$otherEntity=Combat-Entity $exSub.Project @($other,$otherBody);Set-Property $other 'ComponentBody' $otherBody;Set-Property $otherBody 'BoxSize' (Vec3 1 1.8 1);$otherBody.Position=Vec3 .5 65 2.;$navBodies.GetType().GetMethod('AddBody',$flags).Invoke($navBodies,@($otherBody))|Out-Null
 }
 $navBodies.Update([single](1./30.))
 $point=$body.BoundingBox.Center();$dir=$v3.GetMethod('Normalize',[type[]]@($v3)).Invoke($null,@(($point-$eye)));$ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@($eye,$dir))
 $behavior=New-ObjectOf 'Game.SubsystemBucketBlockBehavior';Set-Property $behavior 'SubsystemTerrain' $exSub;Set-Field $behavior 'm_subsystemAudio' $exAudio
 $before=@($inv.GetSlotValue(0),$inv.GetSlotCount(0));(Read-Field $exAudio 'm_queuedSounds').Clear();$hit=$miner.Raycast($ray,[Enum]::Parse($game.GetType('Game.RaycastMode'),'Gathering'),$true,$true,$true)
 $handled=$behavior.OnUse($ray,$miner)
 $uses+=,[ordered]@{template=$name;creative=$creative;context=$context;item=$item;eye=(V $eye);body_position=(V $body.Position);body_size=(V $body.BoxSize);direction=(V $dir);before=$before;raycast=$hit.GetType().Name;handled=$handled;after=@($inv.GetSlotValue(0),$inv.GetSlotCount(0));last=$(if($udder){Read-Field $udder 'm_lastMilkingTime'}else{$null});terrain=$exTerrain.GetCellValue(0,66,2);sounds=(Queued-Sounds)}
}}}}}
$doc=[ordered]@{format='MILKING24/1';assemblies=$hashes;scope='Unmodified original database inheritance, ComponentUdder HasMilk/Milk/Save/Load and ComponentHerdBehavior.CallNearbyCreaturesHelp plus real chase Attack calls. Declared component/body/time contexts; actual bucket OnUse with normal/creative inventories and body/terrain raycasts; not full AI Update evidence.';profiles=$profiles;traces=$traces;herds=$herds;uses=$uses}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 40 -Compress));$raw=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$m=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;udder_profiles=@($profiles.Values|Where-Object{$null-ne$_.udder}).Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;bucket_uses=$uses.Count;herd_courses=$herds.Count;herd_candidates=($herds|ForEach-Object{$_.candidates.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $m -Depth 10));$m|ConvertTo-Json
