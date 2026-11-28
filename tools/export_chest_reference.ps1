# Execute actual ComponentChest/base inventory, widget transfer and chest hit behavior.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/chest24'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
for($i=0;$i-lt1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)};Set-Field $behaviors 'm_blockBehaviorsByContents' $all
$picks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $picks 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo')
foreach($sub in @($behaviors,$picks)){$subs.Add($sub);Set-Field $sub 'm_project' $project};Set-Field $project 'm_subsystems' $subs
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
$components=[Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType);Set-Field $entity 'm_components' $components
$base=$game.GetType('Game.ComponentInventoryBase');$load=$base.GetMethod('Load',$flags);$save=$base.GetMethod('Save',$flags);$acquire=$base.GetMethod('AcquireItems',$sf)
$vd=$entities.GetType('TemplatesDatabase.ValuesDictionary');$chestValues=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('Chest',$true))
$count=[int]$chestValues['Chest']['SlotsCount'];if($count-ne16){throw 'Unexpected source slots'}
function Inventory([bool]$chest){
 $inv=New-ObjectOf $(if($chest){'Game.ComponentChest'}else{'Game.ComponentInventory'});Set-Field $inv 'm_entity' $entity
 $values=[Activator]::CreateInstance($vd);$values.SetValue('SlotsCount',[int]$(if($chest){$count}else{26}));$values.SetValue('Slots',[Activator]::CreateInstance($vd));$values.SetValue('ActiveSlotIndex',[int]0);$load.Invoke($inv,@($values,$null))|Out-Null
 if(!$chest){Set-Field $inv 'm_visibleSlotsCount' ([int]10)};Set-Field $inv 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)));return $inv
}
function RawSlots($inv){return ,@((Read-Field $inv 'm_slots')|ForEach-Object{,@($_.Value,$_.Count)})}
function Slots($inv){$result=@();for($i=0;$i-lt$inv.SlotsCount;$i++){$result+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i))};return ,$result}
$widget=New-Blank 'Game.InventorySlotWidget';$move=$widget.GetType().GetMethod('HandleMoveItem',$flags);$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags)
$blockEntities=New-ObjectOf 'Game.SubsystemBlockEntities';$be=New-ObjectOf 'Game.ComponentBlockEntity';Set-Field $be 'm_entity' $entity
$point=[Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]0,[int]65,[int]1));Set-Property $be 'Coordinates' $point;(Read-Field $blockEntities 'm_blockEntities').Add($point,$be)
$audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' (New-Blank 'Game.SubsystemTime');(Read-Field $audio 'm_listenerPositions').Add((Vec3 .5 65.5 .5))
$behavior=New-ObjectOf 'Game.SubsystemChestBlockBehavior';Set-Field $behavior 'm_subsystemBlockEntities' $blockEntities;Set-Field $behavior 'm_subsystemAudio' $audio
$face=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]0,[int]65,[int]1,[int]0))
$cases=@(
 @{name='sixteen_slots_bounds_variants';ops=@(@('add',15,9,40),@('add',16,9,1),@('add',0,3,41),@('add',15,3,1),@('remove',15,1),@('acquire',9,2),@('acquire',278531,5),@('reload'))},
 @{name='bag_merge_single_and_swap';ops=@(@('bagadd',0,9,5),@('add',0,9,39),@('drag',0,26,0),@('drag',0,27,1),@('bagadd',1,3,12),@('drag',1,27,1),@('drag',1,27,0),@('move',26,2,1),@('reload'),@('drop'))},
 @{name='world_items_empty_partial_full_removed';ops=@(@('hit',9,44,0),@('projectile',90,1,0),@('hit',3,2,1),@('fill',3,40),@('hit',9,5,0),@('projectile',9,1,0),@('remove',7,2),@('hit',3,5,0),@('drop'),@('drop'))}
)
$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217));$ops=@();$values=@(3,9,21,90,91,278531)
for($i=0;$i-lt600;$i++){
 switch($rng.Int(0,5)){
  0{$ops+=,@('add',$rng.Int(0,16),$values[$rng.Int(0,5)],$rng.Int(0,45))}
  1{$ops+=,@('remove',$rng.Int(0,16),$rng.Int(0,45))}
  2{$ops+=,@('acquire',$values[$rng.Int(0,5)],$rng.Int(0,100))}
  3{$ops+=,@('drag',$rng.Int(0,41),$rng.Int(0,41),$rng.Int(0,1))}
  4{$ops+=,@('bagadd',$rng.Int(0,25),$values[$rng.Int(0,5)],$rng.Int(0,45))}
  5{$ops+=,@('move',$rng.Int(0,41),$rng.Int(0,41),1)}
 }
};$cases+=@{name='mixed_600';ops=$ops}
$rows=@();foreach($case in $cases){
 $chest=Inventory $true;$bag=Inventory $false;$frames=@();(Read-Field $picks 'm_pickables').Clear();$components.Clear();$components.Add($chest);$components.Add($be)
 foreach($op in $case.ops){
  $r=$null;$errorText=$null;$itemResult=$null;$sounds=Read-Field $audio 'm_queuedSounds';$sounds.Clear()
  try{switch($op[0]){
   'add'{$chest.AddSlotItems([int]$op[1],[int]$op[2],[int]$op[3]);$r=$true}
   'bagadd'{$bag.AddSlotItems([int]$op[1],[int]$op[2],[int]$op[3]);$r=$true}
   'remove'{$r=$chest.RemoveSlotItems([int]$op[1],[int]$op[2])}
   'acquire'{$r=$acquire.Invoke($null,@($chest,[int]$op[1],[int]$op[2]))}
   {$_-in'move','drag'}{
    $a=[int]$op[1];$b=[int]$op[2];$from=if($a-lt26){$bag}else{$chest};$to=if($b-lt26){$bag}else{$chest};$a=if($a-lt26){$a}else{$a-26};$b=if($b-lt26){$b}else{$b-26}
    if($op[0]-eq'move'){$r=$move.Invoke($widget,@($from,$a,$to,$b,[int]$op[3]))}else{$mode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($op[3]){'SingleItem'}else{'AllItems'}));$r=$drag.Invoke($widget,@($from,$a,$mode,$to,$b))}
   }
   'fill'{for($n=0;$n-lt16;$n++){$chest.RemoveSlotItems($n,99999)|Out-Null;$chest.AddSlotItems($n,[int]$op[1],[int]$op[2])};$r=$true}
   {$_-in'hit','projectile'}{
    $item=New-ObjectOf $(if($op[0]-eq'hit'){'Game.Pickable'}else{'Game.Projectile'});$item.Value=[int]$op[1];if($op[0]-eq'hit'){$item.Count=[int]$op[2]};$item.Position=Vec3 .5 65.5 1.5;$item.ToRemove=[bool]$op[3];$behavior.OnHitByProjectile($face,$item)
    $itemResult=[ordered]@{removed=$item.ToRemove;count=$(if($op[0]-eq'hit'){$item.Count}else{1})};$r=$true
   }
   'reload'{$saved=[Activator]::CreateInstance($vd);$save.Invoke($chest,@($saved,$null))|Out-Null;$saved.SetValue('SlotsCount',[int]16);$chest=Inventory $true;(Read-Field $chest 'm_slots').Clear();$load.Invoke($chest,@($saved,$null))|Out-Null;$components.Clear();$components.Add($chest);$components.Add($be);$r=$true}
   'drop'{$chest.DropAllItems((Vec3 .5 65.5 1.5));$r=$true}
  }}catch{$errorText=$_.Exception.GetBaseException().Message;if($op[0]-notin'add','bagadd'){throw}}
  $drops=@((Read-Field $picks 'm_pickables')|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=@($_.Position.X,$_.Position.Y,$_.Position.Z);velocity=@($_.Velocity.X,$_.Velocity.Y,$_.Velocity.Z)}})
  $soundRows=@($sounds|ForEach-Object{[ordered]@{name=$_.Name;volume=$_.Volume;pitch=$_.Pitch;time=$_.Time}})
  $frames+=,[ordered]@{op=$op;result=$r;error=$errorText;item=$itemResult;bag=(Slots $bag);chest=(Slots $chest);raw=(RawSlots $chest);drops=$drops;sounds=$soundRows}
 };$rows+=,[ordered]@{name=$case.name;frames=$frames};Write-Host "Exported source chest $($case.name)"
}
$xml=[IO.File]::ReadAllText((Join-Path $root 'assets/imported/Widgets/ChestWidget.xml'))
$miner=New-Blank 'Game.ComponentMiner';$creature=New-Blank 'Game.ComponentCreature';$human=New-Blank 'Game.ComponentHumanModel';Set-Property $miner 'ComponentCreature' $creature;Set-Property $creature 'ComponentCreatureModel' $human
$placements=@();foreach($angle in @(0,.7,1.57079632679,2.35619449,3.14159265359,4.71238898038)){
 $q=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),[single]$angle));Set-Field $human 'm_eyeRotation' $q
 $forward=$engine.GetType('Engine.Matrix').GetMethod('CreateFromQuaternion').Invoke($null,@($q)).Forward
 foreach($data in @(0,3,262143)){for($f=0;$f-lt6;$f++){
  $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.Value=3;$hit.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]0,[int]0,[int]0,[int]$f))
  $placed=$blocks[45].GetPlacementValue($null,$miner,[int](45-bor($data-shl14)),$hit)
  $placements+=,[ordered]@{item=(45-bor($data-shl14));face=$f;forward=@($forward.X,$forward.Y,$forward.Z);value=$placed.Value}
 }}
}
$textures=@();foreach($data in @(0,1,2,3,4,16,262143)){for($f=0;$f-lt6;$f++){$textures+=,[ordered]@{value=(45-bor($data-shl14));face=$f;slot=$blocks[45].GetFaceTextureSlot($f,[int](45-bor($data-shl14)))}}}
# Actual base component Save and ValuesDictionary.Save produce the source component XML.
$sample=Inventory $true;$sample.AddSlotItems(0,9,2);$sample.RemoveSlotItems(0,2)|Out-Null;$sample.AddSlotItems(1,45,1);$sample.AddSlotItems(15,278531,3)
$savedInventory=[Activator]::CreateInstance($vd);$save.Invoke($sample,@($savedInventory,$null))|Out-Null
$beValues=[Activator]::CreateInstance($vd);$beValues.SetValue('Coordinates',$point)
$entityValues=[Activator]::CreateInstance($vd);$entityValues.SetValue('BlockEntity',$beValues);$entityValues.SetValue('Chest',$savedInventory)
$projectXml=[System.Xml.Linq.XElement]::Parse('<Project><Entities><Entity Name="Chest" /></Entities></Project>');$entityValues.Save($projectXml.Element('Entities').Element('Entity'))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'source-project.xml'),$projectXml.ToString())
$result=[ordered]@{format='CHEST24/1';assemblies=$hashes;slots=$count;handled_blocks=@($behavior.HandledBlocks);declared_behaviors=[string]$blocks[45].Behaviors;layout_xml=$xml;placements=$placements;textures=$textures;scope='Actual unmodified chest/base Load Save Acquire DropAllItems, widget transfer and chest projectile-hit behavior. Empty item processing behaviors; fixed explicit seed 42. Source supplied minimal entity/subsystem context, no gameplay proof.';cases=$rows}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 35 -Compress))
$manifest=[ordered]@{sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant();cases=$rows.Count;frames=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest))
