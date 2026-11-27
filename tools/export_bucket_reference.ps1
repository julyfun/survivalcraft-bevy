# Execute actual original bucket, miner, inventory and ray methods.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/buckets24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -Shapes -SetupOnly
Initialize-ReferenceShapes -ExtraModels @('SeaUrchin','Starfish','EmptyBucket','FullBucket') -ExtraOnly
foreach($id in @(18,92,226,229,232,233,90,91,93)){$blocks[$id].Initialize()}
$game.GetType('Game.SettingsManager').GetProperty('CreativeReach',$sf).SetValue($null,[single]7.5)
function New-Context($eye,[bool]$creative=$false,$other=$null) {
 $script:terrain=New-ObjectOf 'Game.Terrain';for($x=-2;$x -le 2;$x++){for($z=-2;$z -le 2;$z++){$null=$terrain.AllocateChunk($x,$z)}}
 $script:sub=New-ObjectOf 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 $updater=New-Blank 'Game.TerrainUpdater';Set-Field $updater 'm_terrain' $terrain;Set-Property $sub 'TerrainUpdater' $updater
 $script:behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$behaviorType=$game.GetType('Game.SubsystemBlockBehavior');$empty=[Array]::CreateInstance($behaviorType,0);$script:all=[Array]::CreateInstance($behaviorType.MakeArrayType(),1024)
 for($i=0;$i -lt 1024;$i++){$all[$i]=$empty};Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $sub 'm_subsystemBlockBehaviors' $behaviors
 $views=New-ObjectOf 'Game.SubsystemGameWidgets';Set-Field $sub 'm_subsystemViews' $views
 $script:pickables=New-ObjectOf 'Game.SubsystemPickables';Set-Field $pickables 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo');Set-Field $sub 'm_subsystemPickables' $pickables
 $time=New-Blank 'Game.SubsystemTime';$audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $time
 $info=New-Blank 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';if($creative){$settings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),'Creative')};Set-Property $info 'WorldSettings' $settings
 $water=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';$magma=New-ObjectOf 'Game.SubsystemMagmaBlockBehavior';$plants=New-ObjectOf 'Game.SubsystemWaterPlantBlockBehavior';$bottom=New-ObjectOf 'Game.SubsystemBottomSuckerBlockBehavior'
 foreach($b in @($water,$magma,$plants,$bottom)){Set-Property $b 'SubsystemTerrain' $sub;Set-Property $b 'SubsystemTime' $time;Set-Property $b 'SubsystemAudio' $audio}
 $fire=New-ObjectOf 'Game.SubsystemFireBlockBehavior';Set-Property $fire 'SubsystemTerrain' $sub;Set-Field $magma 'm_subsystemFireBlockBehavior' $fire
 foreach($pair in @(@(18,$water),@(92,$magma),@(232,$plants),@(233,$plants),@(226,$bottom),@(229,$bottom))){$a=[Array]::CreateInstance($behaviorType,1);$a[0]=$pair[1];$all[$pair[0]]=$a}
 $script:body=New-ObjectOf 'Game.ComponentBody';Set-Property $body 'BoxSize' (Vec3 0.5 1.77 0.5);$body.Position=Vec3 $eye[0] ($eye[1]-1.54875) $eye[2];Set-Property $body 'StandingOnValue' 3
 $creature=New-Blank 'Game.ComponentCreature';Set-Property $creature 'ComponentBody' $body
 $model=New-Blank 'Game.ComponentHumanModel';Set-Field $model 'm_eyePosition' (Vec3 $eye[0] $eye[1] $eye[2]);Set-Property $creature 'ComponentCreatureModel' $model
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$field=$entity.GetType().GetField('m_components',$flags);$field.SetValue($entity,[Activator]::CreateInstance($field.FieldType));Set-Field $body 'm_entity' $entity
 $script:inventory=New-ObjectOf 'Game.ComponentInventory';$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic);$slots=$game.GetType('Game.ComponentInventoryBase').GetField('m_slots',$flags).GetValue($inventory)
 for($i=0;$i -lt 3;$i++){$slots.Add([Activator]::CreateInstance($slotType))}
 $bodies=New-ObjectOf 'Game.SubsystemBodies'
 if($other){
  $b=New-ObjectOf 'Game.ComponentBody';Set-Property $b 'BoxSize' (Vec3 $other.size[0] $other.size[1] $other.size[2]);$b.Position=Vec3 $other.position[0] $other.position[1] $other.position[2]
  $e=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$e.GetType().GetField('m_components',$flags).SetValue($e,[Activator]::CreateInstance($field.FieldType));Set-Field $b 'm_entity' $e
  $bodies.GetType().GetMethod('AddBody',$flags).Invoke($bodies,@($b))|Out-Null
 }
 $script:miner=New-ObjectOf 'Game.ComponentMiner';Set-Field $miner 'm_entity' $entity;Set-Property $miner 'ComponentCreature' $creature;Set-Property $miner 'Inventory' $inventory
 foreach($pair in @(@('m_subsystemTerrain',$sub),@('m_subsystemBodies',$bodies),@('m_subsystemMovingBlocks',(New-ObjectOf 'Game.SubsystemMovingBlocks')),@('m_subsystemGameInfo',$info),@('m_subsystemBlockBehaviors',$behaviors),@('m_subsystemAudio',$audio))){Set-Field $miner $pair[0] $pair[1]}
 $script:bucket=New-ObjectOf 'Game.SubsystemBucketBlockBehavior';Set-Property $bucket 'SubsystemTerrain' $sub;Set-Field $bucket 'm_subsystemAudio' $audio
}
function Set-Boxes($boxes){foreach($b in $boxes){for($x=$b[0];$x -le $b[3];$x++){for($y=$b[1];$y -le $b[4];$y++){for($z=$b[2];$z -le $b[5];$z++){$terrain.SetCellValueFast($x,$y,$z,$b[6])}}}}}
function Ray-Result($ray,[string]$mode) {
 $r=$miner.Raycast($ray,[Enum]::Parse($game.GetType('Game.RaycastMode'),$mode),$true,$true,$true)
 if($r.GetType().FullName -eq 'Game.TerrainRaycastResult') {return [ordered]@{kind='terrain';cell=@($r.CellFace.X,$r.CellFace.Y,$r.CellFace.Z);face=$r.CellFace.Face;distance=$r.Distance;point=@(($r.Ray.Position.X+$r.Distance*$r.Ray.Direction.X),($r.Ray.Position.Y+$r.Distance*$r.Ray.Direction.Y),($r.Ray.Position.Z+$r.Distance*$r.Ray.Direction.Z))}}
 if($r.GetType().FullName -eq 'Game.BodyRaycastResult'){return [ordered]@{kind='body';distance=$r.Distance}}
 return [ordered]@{kind='miss'}
}
$rays=@();$modes=@('Digging','Interaction','Gathering');$rayType=$engine.GetType('Engine.Ray3')
foreach($id in @(3,18,92,232,233,52,49)){
 $levels=if($id -in @(18,92,232,233)){0..15}else{@(0)}
 foreach($level in $levels){
  $value=$id -bor ($level -shl 14)
  $starts=@(@(0.5,65.5,3.5),@(3.5,65.1,0.5),@(0.5,68.5,0.5),@(0.5,62.5,0.5),@(0.5,65.05,0.5),@(0.5,68,3.5))
  $directions=@(@(0,0,-1),@(-1,0,0),@(0,-1,0),@(0,1,0),@(0,0,-1),@(0,-0.7,-1))
  for($i=0;$i -lt $starts.Count;$i++){foreach($mode in $modes){
   $eye=$starts[$i];New-Context $eye;Set-Boxes (,@(0,65,0,0,65,0,$value));$d=$directions[$i];$ray=[Activator]::CreateInstance($rayType,@((Vec3 $eye[0] $eye[1] $eye[2]),(Vec3 $d[0] $d[1] $d[2])))
   $rays+=,[ordered]@{name="$id-$level-$i-$mode";eye=$eye;direction=$d;creative=$false;boxes=,@(0,65,0,0,65,0,$value);mode=$mode;result=(Ray-Result $ray $mode)}
  }}
 }
}
foreach($creative in @($false,$true)){foreach($x in @(5.99999,6,6.00001,8.49999,8.5,8.50001)){foreach($mode in $modes){
 $eye=@($x,65.5,0.5);New-Context $eye $creative;Set-Boxes (,@(0,65,0,0,65,0,3));$ray=[Activator]::CreateInstance($rayType,@((Vec3 $x 65.5 0.5),(Vec3 -1 0 0)))
 $rays+=,[ordered]@{name="reach-$creative-$x-$mode";eye=$eye;direction=@(-1,0,0);creative=$creative;boxes=,@(0,65,0,0,65,0,3);mode=$mode;result=(Ray-Result $ray $mode)}
}}}
foreach($x in @(0,1)){foreach($y in @(65,65.5,66)){foreach($mode in $modes){
 $eye=@($x,$y,3.5);New-Context $eye;Set-Boxes (,@(0,65,0,0,65,0,3));$ray=[Activator]::CreateInstance($rayType,@((Vec3 $x $y 3.5),(Vec3 0 0 -1)))
 $rays+=,[ordered]@{name="edge-$x-$y-$mode";eye=$eye;direction=@(0,0,-1);creative=$false;boxes=,@(0,65,0,0,65,0,3);mode=$mode;result=(Ray-Result $ray $mode)}
}}}
$cases=@(
 @{name='gather_water';item=90;boxes=,@(0,65,0,0,65,0,18)},
 @{name='gather_magma';item=90;boxes=,@(0,65,0,0,65,0,92)},
 @{name='gather_flowing_water_rejected';item=90;boxes=,@(0,65,0,0,65,0,(18 -bor (1 -shl 14)))},
 @{name='gather_flowing_magma_rejected';item=90;boxes=,@(0,65,0,0,65,0,(92 -bor (1 -shl 14)))},
 @{name='gather_bucket_data';item=(90 -bor (3 -shl 14));boxes=,@(0,65,0,0,65,0,18)},
 @{name='gather_inside_liquid';item=90;eye=@(0.5,65.5,0.5);boxes=,@(0,65,0,0,65,0,18)},
 @{name='gather_through_stone';item=90;boxes=@(@(0,65,1,0,65,1,3),@(0,65,0,0,65,0,18))},
 @{name='gather_kelp_leaves_water';item=90;boxes=,@(0,65,0,0,65,0,232)},
 @{name='gather_seagrass_leaves_water';item=90;boxes=,@(0,65,0,0,65,0,233)},
 @{name='pour_water';item=91;boxes=,@(0,65,0,0,65,0,3)},
 @{name='pour_magma';item=93;boxes=,@(0,65,0,0,65,0,3)},
 @{name='pour_bucket_data';item=(91 -bor (7 -shl 14));boxes=,@(0,65,0,0,65,0,3)},
 @{name='pour_over_water';item=91;boxes=@(@(0,65,0,0,65,0,3),@(0,65,1,0,65,1,18))},
 @{name='pour_magma_over_water';item=93;boxes=@(@(0,65,0,0,65,0,3),@(0,65,1,0,65,1,18))},
 @{name='pour_over_seagrass';item=91;boxes=@(@(0,65,0,0,65,0,3),@(0,65,1,0,65,1,233))},
 @{name='pour_magma_over_seagrass';item=93;boxes=@(@(0,65,0,0,65,0,3),@(0,65,1,0,65,1,233))},
 @{name='water_y_zero';item=91;eye=@(0.5,0.5,3.5);boxes=,@(0,0,0,0,0,0,3)},
 @{name='magma_y_zero';item=93;eye=@(0.5,0.5,3.5);boxes=,@(0,0,0,0,0,0,3)},
 @{name='water_y_255';item=91;eye=@(0.5,255.5,3.5);boxes=,@(0,255,0,0,255,0,3)},
 @{name='magma_y_255';item=93;eye=@(0.5,255.5,3.5);boxes=,@(0,255,0,0,255,0,3)},
 @{name='water_y_254';item=91;eye=@(0.5,254.5,3.5);boxes=,@(0,254,0,0,254,0,3)},
 @{name='gather_exact_reach';item=90;eye=@(0.5,65.5,6);boxes=,@(0,65,0,0,65,0,18)},
 @{name='gather_outside_reach';item=90;eye=@(0.5,65.5,6.0001);boxes=,@(0,65,0,0,65,0,18)},
 @{name='water_no_target';item=91;boxes=@()},
 @{name='magma_no_target';item=93;boxes=@()},
 @{name='body_blocks_gather';item=90;boxes=,@(0,65,0,0,65,0,18);other=@{position=@(0.5,65,2);size=@(0.5,1.77,0.5)}},
 @{name='body_blocks_pour';item=91;boxes=,@(0,65,0,0,65,0,3);other=@{position=@(0.5,65,2);size=@(0.5,1.77,0.5)}}
)
$output=@()
foreach($case in $cases) {
 $eye=if($case.eye){$case.eye}else{@(0.5,65.5,3.5)};New-Context $eye $false $case.other;Set-Boxes $case.boxes
 $inventory.AddSlotItems(0,[int]$case.item,1);$ray=[Activator]::CreateInstance($rayType,@((Vec3 $eye[0] $eye[1] $eye[2]),(Vec3 0 0 -1)))
 $before=@();$tracked=[Collections.Generic.HashSet[string]]::new()
 foreach($b in $case.boxes){for($x=$b[0];$x -le $b[3];$x++){for($y=$b[1];$y -le $b[4];$y++){for($z=$b[2];$z -le $b[5];$z++){foreach($d in @(@(0,0,0),@(1,0,0),@(-1,0,0),@(0,1,0),@(0,-1,0),@(0,0,1),@(0,0,-1))){$null=$tracked.Add("$($x+$d[0]),$($y+$d[1]),$($z+$d[2])")}}}}}
 $gather=Ray-Result $ray 'Gathering';$interaction=Ray-Result $ray 'Interaction'
 try{$handled=$bucket.OnUse($ray,$miner)}catch{throw "$($case.name): $($_.Exception.ToString())"}
 $after=@();foreach($key in ($tracked|Sort-Object)){$p=$key.Split(',');$after+=,@([int]$p[0],[int]$p[1],[int]$p[2],$terrain.GetCellValue([int]$p[0],[int]$p[1],[int]$p[2]))}
 $otherData=if($case.other){[ordered]@{position=$case.other.position;size=$case.other.size}}else{$null}
 $output+=,[ordered]@{name=$case.name;eye=$eye;direction=@(0,0,-1);item=$case.item;boxes=@($case.boxes);other=$otherData;gather=$gather;interaction=$interaction;handled=$handled;after_cells=$after;slot_value=$inventory.GetSlotValue(0);slot_count=$inventory.GetSlotCount(0);drops=@($pickables.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=@($_.Position.X,$_.Position.Y,$_.Position.Z)}})}
 Write-Host "Exported original bucket $($case.name)"
}
$attachedShapes=@();foreach($id in @(226,229)){for($face=0;$face -lt 6;$face++){for($variant=0;$variant -lt 4;$variant++){
 $data=($face -shl 8) -bor ($variant -shl 11);$boxes=@();foreach($b in $blocks[$id].GetCustomCollisionBoxes($sub,($id -bor ($data -shl 14)))){$boxes+=,@($b.Min.X,$b.Min.Y,$b.Min.Z,$b.Max.X,$b.Max.Y,$b.Max.Z)}
 $attachedShapes+=,[ordered]@{id=$id;data=$data;boxes=$boxes}
}}}
$metadata=@();for($i=0;$i -lt 1024;$i++){$b=$blocks[$i];$metadata+=,[ordered]@{id=$i;digging_transparent=$b.IsDiggingTransparent;placement_transparent=$b.IsPlacementTransparent;interactive=$b.DefaultIsInteractive;gatherable=$b.IsGatherable;cross=$game.GetType('Game.CrossBlock').IsInstanceOfType($b)}}
foreach($name in @('BlocksData.txt','Models/SeaUrchin.bin','Models/Starfish.bin','Models/EmptyBucket.bin','Models/FullBucket.bin')){$hashes[$name]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root "assets/imported/$name")))).ToLowerInvariant()}
$orderedHashes=[ordered]@{};foreach($name in ($hashes.Keys|Sort-Object)){$orderedHashes[$name]=$hashes[$name]};$hashes=$orderedHashes
$bucketMeshes=@();foreach($id in @(90,91,93)){
 $mesh=$blocks[$id].GetType().GetField('m_standaloneBlockMesh',$flags).GetValue($blocks[$id]);$vertices=@()
 for($i=0;$i -lt $mesh.Vertices.Count;$i++){
  $v=$mesh.Vertices[$i]
  $vertices+=,[ordered]@{position=@($v.Position.X,$v.Position.Y,$v.Position.Z);uv=@($v.TextureCoordinates.X,$v.TextureCoordinates.Y);face=[int]$v.Face;color=@([int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
 }
 $b=$blocks[$id];$rotation=$b.FirstPersonRotation;$offset=$b.FirstPersonOffset;$view=$b.GetIconViewOffset($id,$null);$iconOffset=$b.GetIconBlockOffset($id,$null)
 $bucketMeshes+=,[ordered]@{id=$id;draw_scale=2;first_person_scale=$b.FirstPersonScale;first_person_rotation=@($rotation.X,$rotation.Y,$rotation.Z);first_person_offset=@($offset.X,$offset.Y,$offset.Z);icon_scale=$b.GetIconViewScale($id,$null);icon_view=@($view.X,$view.Y,$view.Z);icon_offset=@($iconOffset.X,$iconOffset.Y,$iconOffset.Z);vertices=$vertices;indices=@($mesh.Indices)}
}
$meshDocument=[ordered]@{format='BM24/1';assemblies=$hashes;meshes=$bucketMeshes};[IO.File]::WriteAllText((Join-Path $root 'src/data/bucket-models24.json'),(ConvertTo-Json -InputObject $meshDocument -Depth 15 -Compress))
$result=[ordered]@{format='BK24/1';version='2.4.40.8';assemblies=$hashes;scope='Actual ComponentMiner.Raycast, SubsystemBucketBlockBehavior.OnUse, ComponentInventory and terrain destruction/placement callbacks; one legal max-stack-1 active bucket; empty moving-block set; optional ordinary body without udder. No particle/audio updates or propagation steps.';rays=$rays;cases=$output;metadata=$metadata;attached_boxes=$attachedShapes;bucket_meshes=$bucketMeshes}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40))
$shapeDocument=[ordered]@{format='BI24/1';assemblies=$hashes;shapes=$attachedShapes};[IO.File]::WriteAllText((Join-Path $root 'src/data/fluid-interaction24.json'),(ConvertTo-Json -InputObject $shapeDocument -Depth 15 -Compress))
$manifest=[ordered]@{format='BK24/1';cases=$output.Count;rays=$rays.Count;attached_boxes=$attachedShapes.Count;assemblies=$hashes;sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json')))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
