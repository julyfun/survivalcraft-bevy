# Calls the installed original fluid and body methods; no copied integration equations.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/fluids24'))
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

$cases=@(
 @{name='deep_water_float';ticks=240;position=@(0.5,66,0.5)},
 @{name='shallow_water';ticks=120;position=@(0.5,65,0.5);top=65},
 @{name='fall_into_water';ticks=180;position=@(0.5,72,0.5)},
 @{name='water_walk';ticks=180;position=@(0.5,66,0.5);walk=@(1,0)},
 @{name='water_backward';ticks=180;position=@(0.5,66,0.5);walk=@(0,-1)},
 @{name='water_look_up';ticks=180;position=@(0.5,66,0.5);walk=@(0,1);pitch=0.7},
 @{name='water_look_down';ticks=180;position=@(0.5,66,0.5);walk=@(0,1);pitch=-0.7},
 @{name='water_jump';ticks=180;position=@(0.5,66,0.5);jumps=@(10,40,70)},
 @{name='shallow_crouch';ticks=150;position=@(0.5,65,0.5);top=65;crouch=1;grounded=$true},
 @{name='cow_float_idle';ticks=240;position=@(0.5,66,0.5);template='Cow';idle=$true},
 @{name='horse_water_walk';ticks=180;position=@(0.5,66,0.5);template='Horse';walk=@(0.2,0)},
 @{name='magma_float';ticks=180;position=@(0.5,66,0.5);fluid=92},
 @{name='kelp_float';ticks=180;position=@(0.5,66,0.5);fluid=232},
 @{name='seagrass_float';ticks=180;position=@(0.5,66,0.5);fluid=233},
 @{name='level_three_float';ticks=180;position=@(0.5,66,0.5);level=3},
 @{name='water_flow_x';ticks=180;position=@(0.5,66,0.5);gradient='x'},
 @{name='water_flow_diagonal';ticks=180;position=@(0.5,66,0.5);gradient='diagonal'},
 @{name='negative_boundary';ticks=180;position=@(-16.01,66,-0.01);walk=@(0.3,0.2);time=1234},
 @{name='leave_water';ticks=240;position=@(1.5,66,0.5);walk=@(1,0);edge=$true},
 @{name='enter_water';ticks=240;position=@(4.5,65,0.5);walk=@(-1,0);edge=$true;grounded=$true},
 @{name='feet_gap_below_water';ticks=60;position=@(0.5,65,0.5);bottom=66},
 @{name='mixed_water_magma_column';ticks=120;position=@(0.5,65,0.5);mixed=$true}
)
$dt=[single](1./30.);$output=@()
foreach($case in $cases) {
 if(!$case.template){$case.template='Player'};if(!$case.walk){$case.walk=@(0,0)}
 $terrain=New-ObjectOf 'Game.Terrain';$sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 $bottom=if($case.bottom){$case.bottom}else{65};$top=if($case.top){$case.top}else{68};$id=if($case.fluid){$case.fluid}else{18}
 for($cx=-3;$cx -le 3;$cx++){for($cz=-3;$cz -le 3;$cz++){
  $chunk=$terrain.AllocateChunk($cx,$cz);$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')
  for($x=0;$x -lt 16;$x++){for($z=0;$z -lt 16;$z++){
   $wx=16*$cx+$x;$wz=16*$cz+$z;$chunk.SetCellValueFast($x,64,$z,3)
   for($y=$bottom;$y -le $top;$y++){
    if($case.edge -and $wx -gt 2){continue}
    $level=if($case.level){$case.level}else{0}
    if($case.gradient){$level=[Math]::Clamp(($wx+1000)%8,0,6);if($case.gradient -eq 'diagonal'){$level=[Math]::Clamp(($wx+$wz+2000)%8,0,6)}}
    $data=$level;if($y -eq $top){$data=$data -bor 16}
    $v=$id -bor ($data -shl 14);if($case.mixed -and $y -ge 67){$v=92 -bor ($data -shl 14)}
    $chunk.SetCellValueFast($x,$y,$z,$v)
   }
  }}
 }}
 $bodies=New-ObjectOf 'Game.SubsystemBodies';$time=New-Blank 'Game.SubsystemTime';$moving=New-Blank 'Game.SubsystemMovingBlocks';$mf=$moving.GetType().GetField('m_movingBlockSets',$flags);$mf.SetValue($moving,[Activator]::CreateInstance($mf.FieldType))
 $fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub;Set-Property $fluid 'SubsystemTime' $time
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' $bodies
 $audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $time
  $body=New-ObjectOf 'Game.ComponentBody';$loco=New-ObjectOf 'Game.ComponentLocomotion';$creature=New-Blank 'Game.ComponentCreature';$level=New-Blank 'Game.ComponentLevel';$p=$profiles[$case.template]
  Set-Property $level 'SpeedFactor' ([single]1);Set-Property $creature 'ComponentBody' $body;Set-Property $creature 'ComponentLocomotion' $loco
  $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$field=$entity.GetType().GetField('m_components',$flags);$field.SetValue($entity,[Activator]::CreateInstance($field.FieldType));Set-Field $body 'm_entity' $entity
  $sounds=New-Blank 'Game.ComponentCreatureSounds';$materials=New-Blank 'Game.SubsystemSoundMaterials';Set-Field $materials 'm_subsystemTerrain' $sub;Set-Field $sounds 'm_componentCreature' $creature;Set-Field $sounds 'm_subsystemSoundMaterials' $materials;Set-Property $creature 'ComponentCreatureSounds' $sounds
  $emptySounds=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$soundValues=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'))
  $soundValues['CustomFootstepSounds']=$emptySounds;Set-Field $sounds 'm_valuesDictionary' $soundValues;Set-Field $materials 'm_footstepSoundsValuesDictionary' $emptySounds
  Set-Field $body 'm_subsystemTerrain' $sub;Set-Field $body 'm_subsystemTime' $time;Set-Field $body 'm_subsystemBodies' $bodies;Set-Field $body 'm_subsystemMovingBlocks' $moving;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid;Set-Field $body 'm_subsystemAudio' $audio
  $box=$p.body.BoxSize.Split(',');$air=$p.body.AirDrag.Split(',');$drag=$p.body.WaterDrag.Split(',')
  Set-Property $body 'BoxSize' (Vec3 $box[0] $box[1] $box[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $drag[0] $drag[1]);Set-Property $body 'Mass' ([single]$p.body.Mass);Set-Property $body 'Density' ([single]$p.body.Density);Set-Property $body 'MaxSmoothRiseHeight' ([single]$p.body.MaxSmoothRiseHeight);Set-Property $body 'CanCrouch' ([bool]::Parse($p.body.CanCrouch));$body.IsSmoothRiseEnabled=$true;$body.IsGravityEnabled=$true
  $pos=$case.position;$body.Position=Vec3 $pos[0] $pos[1] $pos[2];$body.Rotation=[Activator]::CreateInstance($engine.GetType('Engine.Quaternion'),@([single]0,[single]0,[single]0,[single]1))
  $velocity=if($case.velocity){$case.velocity}else{@(0,0,0)};$body.Velocity=Vec3 $velocity[0] $velocity[1] $velocity[2]
  if(!$case.airborne){Set-Property $body 'StandingOnValue' 3}
  Set-Field $loco 'm_componentCreature' $creature;Set-Field $loco 'm_componentLevel' $level;Set-Field $loco 'm_subsystemNoise' $noise
  foreach($name in @('WalkSpeed','JumpSpeed','CreativeFlySpeed','AccelerationFactor','InAirWalkFactor','SwimSpeed','FlySpeed')){Set-Property $loco $name ([single]$p.locomotion[$name])};Set-Field $loco 'm_minFrictionFactor' ([single]0)

 if(!$case.grounded){Set-Property $body 'StandingOnValue' $null}
 if($case.crouch){Set-Property $body 'CrouchFactor' ([single]$case.crouch);$body.TargetCrouchFactor=[single]$case.crouch}
 $initialVelocity=@($body.Velocity.X,$body.Velocity.Y,$body.Velocity.Z)
 $bodies.GetType().GetMethod('AddBody',$flags).Invoke($bodies,@($body))|Out-Null
 $rows=@()
 for($tick=1;$tick -le $case.ticks;$tick++) {
  $clock=[double]$case.time+$tick/30.;Set-Field $time 'm_gameTime' $clock
  Set-Property $loco 'LookAngles' (Vec2 0 ([single]$case.pitch))
  $walk=Vec2 $case.walk[0] $case.walk[1];if($walk.LengthSquared() -gt 1){$walk=$v2.GetMethod('Normalize',$sf).Invoke($null,@($walk))}
  if($body.CrouchFactor -gt 0){$walk=Vec2 ([single]($walk.X*[single]0.66)) ([single]($walk.Y*[single]0.66))}
  $engine.GetType('Engine.Time').GetProperty('FrameStartTime',$sf).SetValue($null,($clock+(17.-($body.GetHashCode()%1000))/6.))
  $loco.WalkOrder=if($case.idle){$null}else{$walk};$loco.JumpOrder=[single]$(if($case.jumps -contains $tick){1}else{0})
  Set-Field $body 'm_fluidEffectsPlayed' $true
  try{$normal.Invoke($loco,@($dt))|Out-Null;$body.Update($dt)}catch{throw "$($case.name) tick $tick : $($_.Exception.ToString())"}
  $rows+=,[ordered]@{tick=$tick;time=$clock;position=@($body.Position.X,$body.Position.Y,$body.Position.Z);velocity=@($body.Velocity.X,$body.Velocity.Y,$body.Velocity.Z);standing=$body.StandingOnValue;depth=$body.ImmersionDepth;factor=$body.ImmersionFactor;fluid=$(if($body.ImmersionFluidBlock){$body.ImmersionFluidBlock.BlockIndex}else{$null});crouch=$body.CrouchFactor}
 }
 $output+=,[ordered]@{name=$case.name;template=$case.template;ticks=$case.ticks;position=$case.position;velocity=$initialVelocity;walk=$case.walk;pitch=[single]$case.pitch;idle=[bool]$case.idle;grounded=[bool]$case.grounded;crouch=[single]$case.crouch;bottom=$bottom;top=$top;fluid=$id;level=[int]$case.level;gradient=[string]$case.gradient;edge=[bool]$case.edge;mixed=[bool]$case.mixed;jumps=@($case.jumps|Where-Object{$null -ne $_});frames=$rows}
 Write-Host "Exported original fluids $($case.name)"
}
# Independently exercise surface scanning, missing columns, and the exact 1000-entry cache eviction.
$terrain=New-ObjectOf 'Game.Terrain';Set-Property $sub 'Terrain' $terrain
for($cx=-3;$cx -le 3;$cx++){for($cz=-3;$cz -le 3;$cz++){
 $chunk=$terrain.AllocateChunk($cx,$cz)
 for($x=0;$x -lt 16;$x++){for($z=0;$z -lt 16;$z++){for($y=65;$y -le 68;$y++){$chunk.SetCellValueFast($x,$y,$z,18 -bor $(if($y -eq 68){16 -shl 14}else{0}))}}}
}}
$terrain.SetCellValueFast(0,65,0,232);$terrain.SetCellValueFast(0,68,0,92 -bor (16 -shl 14));$terrain.SetCellValueFast(1,68,0,18 -bor (23 -shl 14));$terrain.SetCellValueFast(2,68,0,18 -bor (31 -shl 14));$terrain.SetCellValueFast(3,254,0,18);$terrain.SetCellValueFast(3,255,0,18)
$fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub;Set-Property $fluid 'SubsystemTime' $time
$points=@(@(0,65,0),@(1,65,0),@(2,65,0),@(3,254,0),@(0,-1,0),@(0,255,0),@(0,69,0),@(0,63,0),@(80,65,0))
for($i=0;$i -lt 1002;$i++){$points+=,@((-32+($i%32)),65,(-32+[int][Math]::Floor($i/32)))}
$points+=,@(-32,65,-32);$points+=,@(-32,65,-32)
$queries=@();$index=0
foreach($p in $points){$clock=100.+$index;$index++;Set-Field $time 'm_gameTime' $clock;$fb=$null;$h=$fluid.GetSurfaceHeight($p[0],$p[1],$p[2],[ref]$fb);$v=$fluid.CalculateFlowSpeed($p[0],$p[1],$p[2]);$queries+=,[ordered]@{cell=$p;time=$clock;height=$h;fluid=$(if($fb){$fb.BlockIndex}else{$null});flow=$(if($null -ne $v){@($v.X,$v.Y)}else{$null})}}
# Actual original helpers, including air's 0.01 sentinel and same-fluid inheritance.
$meshTerrain=New-ObjectOf 'Game.Terrain';$null=$meshTerrain.AllocateChunk(0,0);Set-Property $sub 'Terrain' $meshTerrain
$generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($meshTerrain,$sub,$null,$null,$null,$null))
$white=$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)
$generate=$ft.GetMethod('GenerateFluidTerrainVertices',$flags)
$vertices=@();$random=[System.Random]::new(24)
foreach($id in @(18,92)) {
 $block=$blocks[$id];$block.Initialize();$nh=$ft.GetMethod('CalculateNeighborHeight',$flags);$vh=$ft.GetMethod('CalculateFluidVertexHeight',$sf)
 $palette=@(0,3,18,92,232,233,(18 -bor (16 -shl 14)),(18 -bor (19 -shl 14)),(18 -bor (23 -shl 14)),(92 -bor (16 -shl 14)),(92 -bor (18 -shl 14)),(92 -bor (20 -shl 14)))
 for($i=0;$i -lt 256;$i++) {
  $v=@();for($j=0;$j -lt 9;$j++){$v+=[int]$palette[$random.Next($palette.Count)]};$v[4]=$id -bor ((16+($i%16)) -shl 14)
  $h=@();foreach($value in $v){$h+=[single]$nh.Invoke($block,@([int]$value))}
  $c=[single]$block.GetLevelHeight($i%16);$h[4]=$c
  $corners=@($vh.Invoke($null,@($h[0],$h[1],$h[3],$c)),$vh.Invoke($null,@($h[1],$h[2],$c,$h[5])),$vh.Invoke($null,@($c,$h[5],$h[7],$h[8])),$vh.Invoke($null,@($h[3],$c,$h[6],$h[7])))
  for($j=0;$j -lt 9;$j++){$meshTerrain.SetCellValueFast(7+($j%3),65,7+[int][Math]::Floor($j/3),$v[$j])}
  $subsets=[Array]::CreateInstance($game.GetType('Game.TerrainGeometrySubset'),6)
  for($face=0;$face -lt 6;$face++){$subsets[$face]=New-ObjectOf 'Game.TerrainGeometrySubset'}
  $generate.Invoke($block,@($generator,[int]$v[4],[int]8,[int]65,[int]8,$white,$white,$subsets))|Out-Null
  $top=$subsets[4];if($top.Vertices.Count -ne 4){throw 'Expected original top quad'}
  $uv=@();$ys=@();for($j=0;$j -lt 4;$j++){$vertex=$top.Vertices.Array[$j];$uv+=,@($vertex.Tx,$vertex.Ty);$ys+=$vertex.Y}
  $slot=[int][Math]::Floor($uv[0][0]*16./32767.)+16*[int][Math]::Floor($uv[0][1]*16./32767.)
  $indices=@();for($j=0;$j -lt 6;$j++){$indices+=[int]$top.Indices.Array[$j]}
  $vertices+=,[ordered]@{values=$v;corners=$corners;texture_offset=$slot-$block.DefaultTextureSlot;top_uv=$uv;top_y=$ys;top_indices=$indices}
  foreach($subset in $subsets){$subset.Dispose()}
 }
}
$levels=@();foreach($id in @(18,92,226,229,232,233)){for($level=0;$level -lt 16;$level++){$levels+=,[ordered]@{id=$id;level=$level;height=$fluids[$id].GetLevelHeight($level);friction=$fluids[$id].FrictionFactor}}}
foreach($file in @('BlocksData.txt','Database.xml')){$hashes[$file]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root "assets/imported/$file")))).ToLowerInvariant()}
$result=[ordered]@{format='F24/1';version='2.4.40.8';assemblies=$hashes;dt=$dt;scope='Original NormalMovement/ComponentBody.Update/GetSurfaceHeight/CalculateFlowSpeed. Fixed yaw, no sway/turn properties, base profiles. FrameStartTime adjusted for actual object hash so friction input equals 6*GameTime+17. Presentation splash flag pre-set to suppress audio/particle allocation; no physics methods patched. No runtime fluid spreading.';levels=$levels;queries=$queries;vertices=$vertices;cases=$output}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 30))
$manifest=[ordered]@{format='F24/1';cases=$output.Count;queries=$queries.Count;vertices=$vertices.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;assemblies=$hashes;sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json')))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
