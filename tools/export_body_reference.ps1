# Original two-phase locomotion/body integration with real SubsystemBodies and mass exchange.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/bodies24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -Shapes -SetupOnly
function Component-Parameters($entity,[string]$component) {
 $result=[ordered]@{}
 if($entity.InheritanceParent){$result=Component-Parameters $byGuid[$entity.InheritanceParent] $component}
 $node=$entity.SelectSingleNode("MemberComponentTemplate[@Name='$component']")
 if($node){$values=Parameters $node;foreach($key in $values.Keys){$result[$key]=$values[$key]}}
 return $result
}
$profiles=[ordered]@{}
foreach($name in @('Player','Cow','Horse')) {
 $entity=$db.SelectSingleNode("//EntityTemplate[@Name='$name']")
 $profiles[$name]=[ordered]@{body=(Component-Parameters $entity 'Body');locomotion=(Component-Parameters $entity 'Locomotion')}
}
$a=@{template='Player';position=@(0.5,65,0.5);walk=@(1,0)}
$b=@{template='Player';position=@(2.5,65,0.5);walk=@(0,0)}
$cases=@(
 @{name='player_push_player';ticks=120;actors=@($a,$b)},
 @{name='reverse_update_order';ticks=120;order=@(1,0);actors=@($a,$b)},
 @{name='head_on_players';ticks=120;actors=@($a,@{template='Player';position=@(4.5,65,0.5);walk=@(-1,0)})},
 @{name='player_push_cow';ticks=120;actors=@($a,@{template='Cow';position=@(2.5,65,0.5);walk=@(0,0)})},
 @{name='player_push_idle_cow';ticks=120;actors=@($a,@{template='Cow';position=@(2.5,65,0.5);walk=@(0,0);idle=$true})},
 @{name='cow_push_player';ticks=120;actors=@(@{template='Cow';position=@(0.5,65,0.5);walk=@(0.3,0)},@{template='Player';position=@(3.5,65,0.5);walk=@(0,0)})},
 @{name='horse_push_player';ticks=120;actors=@(@{template='Horse';position=@(0.5,65,0.5);walk=@(0.3,0)},@{template='Player';position=@(3.5,65,0.5);walk=@(0,0)})},
 @{name='fall_onto_player';ticks=120;actors=@(@{template='Player';position=@(0.5,69,0.5);walk=@(0,0);airborne=$true},@{template='Player';position=@(0.5,65,0.5);walk=@(0,0)})},
 @{name='ride_on_walking_player';ticks=120;actors=@(@{template='Player';position=@(0.5,66.77,0.5);walk=@(0,0);standing_body=1},@{template='Player';position=@(0.5,65,0.5);walk=@(1,0)})},
 @{name='push_against_wall';ticks=120;actors=@($a,$b);obstacles=,@(3,65,-2,3,67,2,3)},
 @{name='initial_body_overlap';ticks=90;actors=@(@{template='Player';position=@(1.9,65,0.5);walk=@(0,0)},@{template='Player';position=@(2.3,65,0.5);walk=@(0,0)})},
 @{name='negative_coordinates';ticks=120;actors=@(@{template='Player';position=@(-7.5,65,0.5);walk=@(1,0)},@{template='Player';position=@(-5.5,65,0.5);walk=@(0,0)})},
 @{name='area_boundary';ticks=120;actors=@(@{template='Player';position=@(6.5,65,0.5);walk=@(1,0)},@{template='Player';position=@(8.5,65,0.5);walk=@(0,0)})},
 @{name='z_axis_contact';ticks=120;actors=@(@{template='Player';position=@(0.5,65,-0.5);walk=@(0,1)},@{template='Player';position=@(0.5,65,-2.5);walk=@(0,0)})},
 @{name='three_body_chain';ticks=150;actors=@($a,$b,@{template='Player';position=@(3.5,65,0.5);walk=@(0,0)})},
 @{name='three_body_reverse';ticks=150;order=@(2,1,0);actors=@($a,$b,@{template='Player';position=@(3.5,65,0.5);walk=@(0,0)})},
 @{name='fast_substeps';ticks=90;actors=@(@{template='Player';position=@(0.5,65,0.5);velocity=@(20,0,0);walk=@(0,0)},$b)},
 @{name='heavy_impulse_capped_before_other_body_update';ticks=60;actors=@(@{template='Cow';position=@(0.5,65,0.5);velocity=@(25,0,0);walk=@(0,0)},@{template='Player';position=@(2.0,65,0.5);walk=@(0,0)})},
 @{name='heavy_impulse_with_idle_ground_drag';ticks=60;actors=@(@{template='Cow';position=@(0.5,65,0.5);velocity=@(25,0,0);walk=@(0,0)},@{template='Player';position=@(2.0,65,0.5);walk=@(0,0);idle=$true})},
 @{name='crouch_contact';ticks=120;actors=@(@{template='Player';position=@(0.5,65,0.5);walk=@(1,0);toggles=@(1)},$b)},
 @{name='jump_onto_cow';ticks=120;actors=@(@{template='Player';position=@(2.5,69,0.5);walk=@(0,0);airborne=$true},@{template='Cow';position=@(2.5,65,0.5);walk=@(0,0)})}
)
$dt=[single](1./30.);$output=@()
foreach($case in $cases) {
 $terrain=New-ObjectOf 'Game.Terrain';$sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 for($cx=-2;$cx -le 3;$cx++){for($cz=-2;$cz -le 2;$cz++){$c=$terrain.AllocateChunk($cx,$cz);$c.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid');for($x=0;$x -lt 16;$x++){for($z=0;$z -lt 16;$z++){$c.SetCellValueFast($x,64,$z,3)}}}}
 foreach($box in $case.obstacles){for($x=$box[0];$x -le $box[3];$x++){for($y=$box[1];$y -le $box[4];$y++){for($z=$box[2];$z -le $box[5];$z++){$terrain.SetCellValueFast($x,$y,$z,$box[6])}}}}
 $bodies=New-ObjectOf 'Game.SubsystemBodies';$time=New-Blank 'Game.SubsystemTime';$moving=New-Blank 'Game.SubsystemMovingBlocks';$mf=$moving.GetType().GetField('m_movingBlockSets',$flags);$mf.SetValue($moving,[Activator]::CreateInstance($mf.FieldType))
 $fluid=New-Blank 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' $bodies
 $audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $time
 $bodyList=@();$locos=@();$counters=@();$descriptors=@()
 foreach($actor in $case.actors) {
  $body=New-ObjectOf 'Game.ComponentBody';$loco=New-ObjectOf 'Game.ComponentLocomotion';$creature=New-Blank 'Game.ComponentCreature';$level=New-Blank 'Game.ComponentLevel';$p=$profiles[$actor.template]
  Set-Property $level 'SpeedFactor' ([single]1);Set-Property $creature 'ComponentBody' $body;Set-Property $creature 'ComponentLocomotion' $loco
  $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$field=$entity.GetType().GetField('m_components',$flags);$field.SetValue($entity,[Activator]::CreateInstance($field.FieldType));Set-Field $body 'm_entity' $entity
  $sounds=New-Blank 'Game.ComponentCreatureSounds';$materials=New-Blank 'Game.SubsystemSoundMaterials';Set-Field $materials 'm_subsystemTerrain' $sub;Set-Field $sounds 'm_componentCreature' $creature;Set-Field $sounds 'm_subsystemSoundMaterials' $materials;Set-Property $creature 'ComponentCreatureSounds' $sounds
  Set-Field $body 'm_subsystemTerrain' $sub;Set-Field $body 'm_subsystemTime' $time;Set-Field $body 'm_subsystemBodies' $bodies;Set-Field $body 'm_subsystemMovingBlocks' $moving;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid;Set-Field $body 'm_subsystemAudio' $audio
  $box=$p.body.BoxSize.Split(',');$air=$p.body.AirDrag.Split(',');$drag=$p.body.WaterDrag.Split(',')
  Set-Property $body 'BoxSize' (Vec3 $box[0] $box[1] $box[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $drag[0] $drag[1]);Set-Property $body 'Mass' ([single]$p.body.Mass);Set-Property $body 'Density' ([single]$p.body.Density);Set-Property $body 'MaxSmoothRiseHeight' ([single]$p.body.MaxSmoothRiseHeight);Set-Property $body 'CanCrouch' ([bool]::Parse($p.body.CanCrouch));$body.IsSmoothRiseEnabled=$true;$body.IsGravityEnabled=$true
  $pos=$actor.position;$body.Position=Vec3 $pos[0] $pos[1] $pos[2];$body.Rotation=[Activator]::CreateInstance($engine.GetType('Engine.Quaternion'),@([single]0,[single]0,[single]0,[single]1))
  $velocity=if($actor.velocity){$actor.velocity}else{@(0,0,0)};$body.Velocity=Vec3 $velocity[0] $velocity[1] $velocity[2]
  if(!$actor.airborne){Set-Property $body 'StandingOnValue' 3}
  Set-Field $loco 'm_componentCreature' $creature;Set-Field $loco 'm_componentLevel' $level;Set-Field $loco 'm_subsystemNoise' $noise
  foreach($name in @('WalkSpeed','JumpSpeed','CreativeFlySpeed','AccelerationFactor','InAirWalkFactor','SwimSpeed','FlySpeed')){Set-Property $loco $name ([single]$p.locomotion[$name])};Set-Field $loco 'm_minFrictionFactor' ([single]0)
  $counter=[int[]]@(0);$handler={param($other) $counter[0]++}.GetNewClosure();$body.add_CollidedWithBody($handler);$counters+=,$counter
  $bodies.GetType().GetMethod('AddBody',$flags).Invoke($bodies,@($body))|Out-Null
  $bodyList+=,$body;$locos+=,$loco
  $descriptors+=,[ordered]@{template=$actor.template;position=$actor.position;velocity=$velocity;walk=$actor.walk;idle=[bool]$actor.idle;toggles=@($actor.toggles|Where-Object{$null -ne $_});airborne=[bool]$actor.airborne;standing_body=$(if($actor.ContainsKey('standing_body')){[int]$actor.standing_body}else{-1})}
 }
 for($i=0;$i -lt $bodyList.Count;$i++){if($case.actors[$i].ContainsKey('standing_body')){Set-Property $bodyList[$i] 'StandingOnValue' 0;Set-Property $bodyList[$i] 'StandingOnBody' $bodyList[$case.actors[$i].standing_body]}}
 $order=if($case.order){$case.order}else{@(0..($bodyList.Count-1))};$rows=@()
 for($tick=1;$tick -le $case.ticks;$tick++) {
  for($i=0;$i -lt $bodyList.Count;$i++) {
   $actor=$case.actors[$i];$body=$bodyList[$i];$loco=$locos[$i]
   if($actor.toggles -contains $tick){if($body.TargetCrouchFactor -eq 0){if($null -ne $body.StandingOnValue){$body.TargetCrouchFactor=[single]1}}else{$body.TargetCrouchFactor=[single]0}}
   $walk=Vec2 $actor.walk[0] $actor.walk[1];if($walk.LengthSquared() -gt 1){$walk=$v2.GetMethod('Normalize',$sf).Invoke($null,@($walk))};if($body.CrouchFactor -gt 0){$walk=Vec2 ([single]($walk.X*[single]0.66)) ([single]($walk.Y*[single]0.66))}
   $loco.WalkOrder=if($actor.idle){$null}else{$walk};$loco.JumpOrder=[single]0
   try{$normal.Invoke($loco,@($dt))|Out-Null}catch{throw "$($case.name) drive $i tick $tick : $($_.Exception.ToString())"}
  }
  foreach($i in $order){try{$bodyList[$i].Update($dt)}catch{throw "$($case.name) body $i tick $tick : $($_.Exception.ToString())"}}
  $states=@();for($i=0;$i -lt $bodyList.Count;$i++){
   $body=$bodyList[$i];$standing=-1;for($j=0;$j -lt $bodyList.Count;$j++){if([object]::ReferenceEquals($body.StandingOnBody,$bodyList[$j])){$standing=$j}}
   $states+=,[ordered]@{position=@($body.Position.X,$body.Position.Y,$body.Position.Z);velocity=@($body.Velocity.X,$body.Velocity.Y,$body.Velocity.Z);standing=$body.StandingOnValue;standing_body=$standing;standing_velocity=@($body.StandingOnVelocity.X,$body.StandingOnVelocity.Y,$body.StandingOnVelocity.Z);contacts=$counters[$i][0];crouch=$body.CrouchFactor;target=$body.TargetCrouchFactor;crushed=$body.CrushedTime}
  }
  $rows+=,[ordered]@{tick=$tick;bodies=$states}
 }
 $output+=,[ordered]@{name=$case.name;ticks=$case.ticks;order=$order;actors=$descriptors;obstacles=@($case.obstacles|Where-Object{$null -ne $_});frames=$rows}
 Write-Host "Exported original dynamic bodies $($case.name)"
}
foreach($file in @('BlocksData.txt','Database.xml')){$hashes[$file]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root "assets/imported/$file")))).ToLowerInvariant()}
$result=[ordered]@{format='B24/1';version='2.4.40.8';assemblies=$hashes;dt=$dt;profiles=$profiles;scope='Unmodified NormalMovement for all actors, then original ComponentBody.Update in explicit order; actual SubsystemBodies registration/grid; template base values without creature random scaling, no fluids/mounts/moving blocks/AI listeners';cases=$output}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 35))
$manifest=[ordered]@{format='B24/1';cases=$output.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;states=($output|ForEach-Object{$_.ticks*$_.actors.Count}|Measure-Object -Sum).Sum;assemblies=$hashes;sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json')))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
