# Execute original inventory/widget/damage methods without a graphics device.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/inventory24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subList=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
for($i=0;$i -lt 1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)}
Set-Field $behaviors 'm_blockBehaviorsByContents' $all;$subList.Add($behaviors);Set-Field $project 'm_subsystems' $subList
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
$widget=New-Blank 'Game.InventorySlotWidget';$move=$widget.GetType().GetMethod('HandleMoveItem',$flags);$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags)
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$inventoryType=$game.GetType('Game.ComponentInventoryBase');$acquire=$inventoryType.GetMethod('AcquireItems',$sf);$find=$inventoryType.GetMethod('FindAcquireSlotForItem',$sf)
function Inventory($initial,[int]$visible=10){
 $inventory=New-ObjectOf 'Game.ComponentInventory';Set-Field $inventory 'm_entity' $entity;Set-Field $inventory 'm_visibleSlotsCount' $visible
 $slots=Read-Field $inventory 'm_slots';for($i=0;$i -lt 26;$i++){$slots.Add([Activator]::CreateInstance($slotType))}
 foreach($s in $initial){if($s){$inventory.AddSlotItems([int]$s[0],[int]$s[1],[int]$s[2])}}
 return $inventory
}
function Snapshot($inv){$slots=@();for($i=0;$i -lt 26;$i++){$slots+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i))};return ,$slots}
$max=$blocks[9].MaxStacking
$cases=@(
 @{name='matching_before_empty';initial=@(@(5,9,($max-2)),@(13,9,($max-1)));ops=@(@('acquire',9,8),@('remove',5,9999),@('acquire',9,2))},
 @{name='merge_and_swap';initial=@(@(0,9,5),@(1,3,12),@(2,9,($max-1)));ops=@(@('drag',0,2,0),@('drag',0,1,1),@('drag',0,1,0),@('move',1,3,1),@('drag',2,4,1),@('drag',4,1,0))},
 @{name='slot_bounds';initial=@();ops=@(@('add',25,9,$max),@('add',26,9,1),@('add',-1,9,1),@('remove',26,99),@('remove',-1,99),@('add',25,3,1),@('add',25,9,1),@('move',25,25,1),@('remove',25,9999))},
 @{name='hidden_toolbar';visible=3;initial=,@(10,9,1);ops=@(@('acquire',9,($max*5)),@('drag',0,9,0),@('drag',0,2,0),@('move',10,8,1))},
 @{name='single_stack_items';initial=@(@(0,90,1),@(1,93,1),@(2,91,1));ops=@(@('acquire',90,4),@('drag',0,1,0),@('drag',2,1,1),@('remove',0,1),@('acquire',91,2))},
 @{name='variant_separation';initial=@(@(0,3,2),@(1,(3-bor(1-shl14)),5));ops=@(@('move',1,0,1),@('acquire',(3-bor(1-shl14)),3),@('drag',0,1,0))}
)
$full=@();for($i=0;$i -lt 26;$i++){$full+=,@($i,3,$blocks[3].MaxStacking)}
$cases+=@{name='full_and_released';initial=$full;ops=@(@('acquire',9,100),@('remove',18,9999),@('acquire',9,100),@('acquire',3,1),@('remove',0,1),@('acquire',3,2))}
$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217));$randomOps=@();$values=@(3,9,21,52,90,91,93,131,(3-bor(1-shl14)))
for($i=0;$i -lt 1000;$i++){
 switch($rng.Int(0,4)){
  0 {$randomOps+=,@('acquire',$values[$rng.Int(0,$values.Count-1)],$rng.Int(1,100))}
  1 {$randomOps+=,@('remove',$rng.Int(0,25),$rng.Int(1,50))}
  2 {$randomOps+=,@('move',$rng.Int(0,25),$rng.Int(0,25),$rng.Int(1,50))}
  3 {$randomOps+=,@('drag',$rng.Int(0,25),$rng.Int(0,25),$rng.Int(0,1))}
  4 {$randomOps+=,@('add',$rng.Int(0,25),$values[$rng.Int(0,$values.Count-1)],$rng.Int(0,50))}
 }
}
$cases+=@{name='seeded_mixed_1000';initial=@();ops=$randomOps}
$rows=@()
foreach($case in $cases){
 $visible=if($case.ContainsKey('visible')){$case.visible}else{10};$inv=Inventory $case.initial $visible;$frames=@()
 foreach($op in $case.ops){
  $errorText=$null;$result=$null
  try{switch($op[0]){
   'acquire' {$result=[int]$acquire.Invoke($null,@($inv,[int]$op[1],[int]$op[2]))}
   'add' {$inv.AddSlotItems([int]$op[1],[int]$op[2],[int]$op[3]);$result=$true}
   'remove' {$result=$inv.RemoveSlotItems([int]$op[1],[int]$op[2])}
   'move' {$result=$move.Invoke($widget,@($inv,[int]$op[1],$inv,[int]$op[2],[int]$op[3]))}
   'drag' {$mode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($op[3]){'SingleItem'}else{'AllItems'}));$result=$drag.Invoke($widget,@($inv,[int]$op[1],$mode,$inv,[int]$op[2]))}
  }}catch{$errorText=$_.Exception.GetBaseException().Message}
  $frames+=,[ordered]@{op=$op;result=$result;error=$errorText;slots=(Snapshot $inv)}
 }
 $rows+=,[ordered]@{name=$case.name;visible=$visible;initial=$case.initial;frames=$frames}
 Write-Host "Exported original inventory $($case.name)"
}
$metadata=@();$damageSamples=@();$manager=$game.GetType('Game.BlocksManager');$damageMethod=$manager.GetMethod('DamageItem',$sf)
for($id=0;$id -lt 1024;$id++){
 $b=$blocks[$id];$mask=$b.GetDamage([int]($id-bor(0x3ffff-shl14)));$shift=0
 if($mask){for($bit=0;$bit -lt 18;$bit++){if($b.GetDamage([int]($id-bor(1-shl($bit+14))))){$shift=$bit;break}}}
 $preserve=($b.SetDamage([int]($id-bor(0x3ffff-shl14)),0)-shr14)-band0x3ffff
 $replacement=$b.GetDamageDestructionValue($id);$replaceMask=0
 for($bit=0;$bit -lt 18;$bit++){if(($b.GetDamageDestructionValue([int]($id-bor(1-shl($bit+14))))-bxor$replacement)-band(1-shl($bit+14))){$replaceMask=$replaceMask-bor(1-shl$bit)}}
 $metadata+=,[ordered]@{id=$id;durability=$b.Durability;shift=$shift;mask=$mask;preserve=$preserve;wrap=($b.GetDamage($b.SetDamage($id,$mask+1))-eq0);replacement=$replacement;replacement_mask=$replaceMask}
 if($id-lt300){foreach($data in @(0,1,15,255,4095,65535,262143)){
  $value=[int]($id-bor($data-shl14));foreach($n in @(0,1,2,[Math]::Max(0,$b.Durability),[Math]::Max(1,$b.Durability+1))){$damageSamples+=,[ordered]@{value=$value;damage=$n;get=$b.GetDamage($value);set=$b.SetDamage($value,$n);next=$damageMethod.Invoke($null,@($value,[int]$n))}}
 }}
}
foreach($name in @('BlocksData.txt','Database.xml')){$hashes[$name]=(Get-FileHash (Join-Path $root "assets/imported/$name")).Hash.ToLowerInvariant()}
$result=[ordered]@{format='I24/1';version='2.4.40.8';assemblies=$hashes;scope='Actual ComponentInventoryBase/ComponentInventory acquisition, remove/add and private InventorySlotWidget move/drag. 26 slots; item-processing behaviors empty, sounds disabled by default. Visibility capacity tested without a player frame; hide-triggered drops excluded. Actual GetDamage, SetDamage and BlocksManager.DamageItem on 300 IDs, seven data patterns and five damage counts.';cases=$rows;damage=$damageSamples}
$properties=[ordered]@{format='ID24/1';assemblies=$hashes;items=$metadata}
[IO.File]::WriteAllText((Join-Path $root 'src/data/item-damage24.json'),(ConvertTo-Json -InputObject $properties -Depth 10 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40 -Compress))
$manifest=[ordered]@{format='I24/1';cases=$rows.Count;operations=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;damage_samples=$damageSamples.Count;assemblies=$hashes;sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
