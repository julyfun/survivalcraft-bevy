# Execute original body/locomotion and eye methods, including recovery and ledge guards.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/stance24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -Shapes -SetupOnly
$cases=@(
 @{name='crouch_transition';ticks=60;walk=@(0,0);toggles=@(1)},
 @{name='crouch_then_stand';ticks=90;walk=@(0,0);toggles=@(1,45)},
 @{name='crouch_walk';ticks=120;walk=@(1,0);toggles=@(1)},
 @{name='crouch_backward';ticks=90;walk=@(0,-1);toggles=@(1)},
 @{name='crouch_jump';ticks=120;walk=@(1,0);toggles=@(1);jump=40},
 @{name='air_toggle_ignored';ticks=90;walk=@(0,0);toggles=@(6);jump=1},
 @{name='narrow_one_metre';ticks=180;walk=@(1,0);toggles=@(1);obstacles=,@(2,66,-2,12,66,2,3)},
 @{name='standing_narrow_blocked';ticks=120;walk=@(1,0);obstacles=,@(2,66,-2,12,66,2,3)},
 @{name='stand_under_roof';ticks=240;walk=@(1,0);toggles=@(1,85,190);obstacles=,@(2,66,-2,5,66,2,3)},
 @{name='upper_slab_roof';ticks=180;walk=@(1,0);toggles=@(1);obstacles=,@(2,66,-2,12,66,2,(52 -bor (1 -shl 14)))},
 @{name='crouch_edge_x';ticks=150;walk=@(1,0);toggles=@(1);obstacles=,@(2,64,-32,63,64,47,0)},
 @{name='crouch_edge_negative_x';ticks=150;walk=@(-1,0);toggles=@(1);obstacles=,@(-32,64,-32,-1,64,47,0)},
 @{name='crouch_edge_negative_z';ticks=150;walk=@(0,1);toggles=@(1);obstacles=,@(-32,64,-32,63,64,-1,0)},
 @{name='crouch_edge_z';ticks=150;walk=@(0,-1);toggles=@(1);obstacles=,@(-32,64,2,63,64,47,0)},
 @{name='crouch_edge_diagonal';ticks=150;walk=@(1,-1);toggles=@(1);obstacles=@(@(2,64,-32,63,64,47,0),@(-32,64,2,63,64,47,0))},
 @{name='embed_wall';ticks=60;walk=@(0,0);start=@(1.9,65,0.5);obstacles=,@(2,65,-2,2,66,2,3)},
 @{name='embed_wall_negative';ticks=60;walk=@(0,0);start=@(-0.1,65,0.5);obstacles=,@(0,65,-2,0,66,2,3)},
 @{name='embed_corner';ticks=60;walk=@(0,0);start=@(1.9,65,1.9);obstacles=@(@(2,65,-2,2,66,4,3),@(-2,65,2,4,66,2,3))},
 @{name='embedded_ceiling_forces_crouch';ticks=60;walk=@(0,0);obstacles=,@(-2,66,-2,2,66,2,3)},
 @{name='fully_crushed';ticks=60;walk=@(0,0);obstacles=,@(-2,65,-2,2,67,2,3)},
 @{name='release_in_narrow_space';ticks=90;walk=@(0,0);initial_crouch=1;toggles=@(1);obstacles=,@(-2,66,-2,2,66,2,3)}
)
$cases+=@(
 @{name='crouch_with_shift_held';ticks=120;walk=@(1,0);vertical=-1;toggles=@(1)},
 @{name='walking_with_space_held';ticks=120;walk=@(1,0);vertical=1;jump=40},
 @{name='crouch_diagonal_shift_held';ticks=120;walk=@(1,-1);vertical=-1;toggles=@(1)},
 @{name='narrow_negative_coordinates';ticks=180;walk=@(1,0);start=@(-16.5,65,0.5);toggles=@(1);obstacles=,@(-15,66,-2,-5,66,2,3)},
 @{name='narrow_across_chunk_boundary';ticks=180;walk=@(1,0);start=@(14.5,65,0.5);toggles=@(1);obstacles=,@(16,66,-2,26,66,2,3)}
)
for($i=0;$i -lt 4;$i++){$cases+=@{name="crouch_camera_rotation_$i";ticks=60;walk=@(0,0);yaw=([single]($i*[Math]::PI/2));toggles=@(1)}}
$output=@();$dt=[single](1./30.)
$offsets=@();foreach($p in $game.GetType('Game.ComponentBody').GetField('m_freeSpaceOffsets',$sf).GetValue($null)){$offsets+=,@($p.X,$p.Y,$p.Z)}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'free-space-offsets.json'),(ConvertTo-Json -InputObject $offsets -Compress))
foreach($case in $cases) {
 $terrain=New-ObjectOf 'Game.Terrain';$sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 for($cx=-2;$cx -le 3;$cx++){for($cz=-2;$cz -le 2;$cz++){
  $c=$terrain.AllocateChunk($cx,$cz);$c.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')
  for($x=0;$x -lt 16;$x++){for($z=0;$z -lt 16;$z++){$c.SetCellValueFast($x,64,$z,3)}}
 }}
 foreach($box in $case.obstacles){for($x=$box[0];$x -le $box[3];$x++){for($y=$box[1];$y -le $box[4];$y++){for($z=$box[2];$z -le $box[5];$z++){$terrain.SetCellValueFast($x,$y,$z,$box[6])}}}}
 $body=New-ObjectOf 'Game.ComponentBody';$loco=New-ObjectOf 'Game.ComponentLocomotion';$creature=New-Blank 'Game.ComponentCreature';$level=New-Blank 'Game.ComponentLevel';$human=New-Blank 'Game.ComponentHumanModel'
 Set-Property $level 'SpeedFactor' ([single]1);Set-Property $creature 'ComponentBody' $body;Set-Property $creature 'ComponentLocomotion' $loco;Set-Field $human 'm_componentCreature' $creature
 $sounds=New-Blank 'Game.ComponentCreatureSounds';$materials=New-Blank 'Game.SubsystemSoundMaterials';Set-Field $materials 'm_subsystemTerrain' $sub
 Set-Field $sounds 'm_componentCreature' $creature;Set-Field $sounds 'm_subsystemSoundMaterials' $materials;Set-Property $creature 'ComponentCreatureSounds' $sounds
 $bodies=New-ObjectOf 'Game.SubsystemBodies';$moving=New-Blank 'Game.SubsystemMovingBlocks';$mf=$moving.GetType().GetField('m_movingBlockSets',$flags);$mf.SetValue($moving,[Activator]::CreateInstance($mf.FieldType))
 $time=New-Blank 'Game.SubsystemTime';$fluid=New-Blank 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub
 $audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $time;Set-Field $body 'm_subsystemAudio' $audio
 Set-Field $body 'm_subsystemTerrain' $sub;Set-Field $body 'm_subsystemTime' $time;Set-Field $body 'm_subsystemBodies' $bodies;Set-Field $body 'm_subsystemMovingBlocks' $moving;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid
 $box=$profile.body.BoxSize.Split(',');$air=$profile.body.AirDrag.Split(',');$drag=$profile.body.WaterDrag.Split(',')
 Set-Property $body 'BoxSize' (Vec3 $box[0] $box[1] $box[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $drag[0] $drag[1]);Set-Property $body 'Mass' ([single]$profile.body.Mass);Set-Property $body 'Density' ([single]$profile.body.Density)
 Set-Property $body 'MaxSmoothRiseHeight' ([single]$profile.body.MaxSmoothRiseHeight);Set-Property $body 'CanCrouch' ([bool]::Parse($profile.body.CanCrouch));$body.IsSmoothRiseEnabled=$true;$body.IsGravityEnabled=$true
 $start=if($case.start){$case.start}else{@(0.5,65,0.5)};$body.Position=Vec3 $start[0] $start[1] $start[2]
 $yaw=if($case.yaw){[single]$case.yaw}else{[single]0}
 $body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),$yaw))
 Set-Property $body 'StandingOnValue' 3
 if($case.initial_crouch){Set-Property $body 'CrouchFactor' ([single]$case.initial_crouch);$body.TargetCrouchFactor=[single]$case.initial_crouch}
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' $bodies
 Set-Field $loco 'm_componentCreature' $creature;Set-Field $loco 'm_componentLevel' $level;Set-Field $loco 'm_subsystemNoise' $noise
 foreach($name in @('WalkSpeed','JumpSpeed','CreativeFlySpeed','AccelerationFactor','InAirWalkFactor','SwimSpeed','FlySpeed')){Set-Property $loco $name ([single]$profile.locomotion[$name])}
 Set-Field $loco 'm_minFrictionFactor' ([single]0)
 $rows=@()
 for($tick=1;$tick -le $case.ticks;$tick++) {
  if($case.toggles -contains $tick){if($body.TargetCrouchFactor -eq 0){if($null -ne $body.StandingOnValue){$body.TargetCrouchFactor=[single]1}}else{$body.TargetCrouchFactor=[single]0}}
  $vertical=if($case.vertical){[single]$case.vertical}else{[single]0}
  $move=Vec3 $case.walk[0] $vertical $case.walk[1];if($move.LengthSquared() -gt 1){$move=$v3.GetMethod('Normalize',$sf).Invoke($null,@($move))}
  $walk=Vec2 $move.X $move.Z
  if($body.CrouchFactor -gt 0){$walk=Vec2 ([single]($walk.X*[single]0.66)) ([single]($walk.Y*[single]0.66))}
  $loco.WalkOrder=$walk;$loco.JumpOrder=if($case.jump -eq $tick){[single]1}else{[single]0}
  try{$normal.Invoke($loco,@($dt))|Out-Null;$body.Update($dt);$eye=$human.GetType().GetMethod('CalculateEyePosition',$flags).Invoke($human,@())}catch{throw "$($case.name) tick $tick : $($_.Exception.ToString())"}
  $rows+=,[ordered]@{tick=$tick;position=@($body.Position.X,$body.Position.Y,$body.Position.Z);velocity=@($body.Velocity.X,$body.Velocity.Y,$body.Velocity.Z);standing=$body.StandingOnValue;crouch=$body.CrouchFactor;target=$body.TargetCrouchFactor;crushed=$body.CrushedTime;eye=@($eye.X,$eye.Y,$eye.Z)}
 }
 $output+=,[ordered]@{name=$case.name;ticks=$case.ticks;walk=$case.walk;vertical=$vertical;yaw=$yaw;toggles=@($case.toggles|Where-Object{$null -ne $_});jump_tick=$(if($case.jump){$case.jump}else{-1});start=$start;initial_crouch=$(if($case.initial_crouch){$case.initial_crouch}else{0});obstacles=@($case.obstacles|Where-Object{$null -ne $_});frames=$rows}
 Write-Host "Exported original stance $($case.name)"
}
foreach($file in @('BlocksData.txt','Database.xml','Models/Slab.bin','Models/Stairs.bin')){$hashes[$file]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root "assets/imported/$file")))).ToLowerInvariant()}
$rules=@();foreach($id in @(0,3,49,52)){$rules+=,[ordered]@{id=$id;collidable=$blocks[$id].IsCollidable;friction=$blocks[$id].FrictionFactor;no_smooth_rise=$blocks[$id].NoSmoothRise}}
$result=[ordered]@{format='ST24/1';version='2.4.40.8';assemblies=$hashes;dt=$dt;profile=$profile;blocks=$rules;scope='Original NormalMovement, ComponentBody.Update, CalculateEyePosition; player toggle and 0.66 walk-order mapping from ComponentGui/ComponentPlayer; no fluid or dynamic bodies, audio queued but not played';cases=$output}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 30))
$manifest=[ordered]@{format='ST24/1';cases=$output.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;assemblies=$hashes;files=[ordered]@{}}
foreach($file in @('reference.json','free-space-offsets.json')){$manifest.files[$file]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $OutputDirectory $file)))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
