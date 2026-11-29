[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/item-processing-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$terrain=New-Blank 'Game.SubsystemTerrain';$subs.Add($terrain)
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior')
$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
foreach($i in 0..1023){$all[$i]=[Array]::CreateInstance($bt,0)}
$handlers=@()
foreach($pair in @(@(191,'SubsystemBowBlockBehavior'),@(200,'SubsystemCrossbowBlockBehavior'),@(212,'SubsystemMusketBlockBehavior'))){
 $behavior=New-ObjectOf ('Game.'+$pair[1]);$array=[Array]::CreateInstance($bt,1);$array[0]=$behavior;$all[$pair[0]]=$array
 Set-Field $behavior 'm_project' $project;$handlers+=,[ordered]@{id=$pair[0];type=$pair[1];implicit_blocks_data=$blocks[$pair[0]].Behaviors}
}
Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $behaviors 'm_project' $project;$subs.Add($behaviors);Set-Field $project 'm_subsystems' $subs
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$widget=New-Blank 'Game.InventorySlotWidget';$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags);$move=$widget.GetType().GetMethod('HandleMoveItem',$flags)
function New-Inventory([string]$kind,$initial){
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
 Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
 $type=switch($kind){'bag'{'ComponentInventory'}'creative'{'ComponentCreativeInventory'}'table'{'ComponentCraftingTable'}'chest'{'ComponentChest'}'furnace'{'ComponentFurnace'}}
 $inventory=New-ObjectOf ('Game.'+$type);Set-Field $inventory 'm_entity' $entity;(Read-Field $entity 'm_components').Add($inventory)
 $slots=Read-Field $inventory 'm_slots';$count=switch($kind){'table'{11}'chest'{16}'furnace'{5}'creative'{if(@($initial|Where-Object{$_[0]-ge26}).Count){27}else{26}}default{26}}
 foreach($i in 0..($count-1)){if($kind-eq'creative'){$slots.Add(0)}else{$slots.Add([Activator]::CreateInstance($slotType))}}
 if($kind-eq'creative'){Set-Property $inventory 'OpenSlotsCount' ([int]26)}
 if($kind-eq'bag'){$inventory.VisibleSlotsCount=7}
 if($kind-eq'table'){Set-Field $inventory 'm_craftingGridSize' ([int]3)}
 if($kind-eq'furnace'){Set-Field $inventory 'm_furnaceSize' ([int]2)}
 foreach($s in $initial){if($s){if($kind-eq'creative'){$slots[$s[0]]=[int]$s[1]}else{$slots[$s[0]].Value=[int]$s[1];$slots[$s[0]].Count=[int]$s[2]}}}
 return $inventory
}
function Slots($inventory){$rows=@();foreach($i in 0..($inventory.SlotsCount-1)){$rows+=,@($inventory.GetSlotValue($i),$inventory.GetSlotCount($i))};return ,$rows}
function Value([int]$id,[int]$data){return [int]($id-bor($data-shl14))}
$probes=@();$ammo=@(3,109,205,191)
foreach($type in 0..15){$ammo+=,(Value 192 $type);$ammo+=,(Value 214 $type)}
$ammo+=,(Value 192 262136);$ammo+=,(Value 214 131074)
foreach($id in @(191,200,212)){
 foreach($data in @(0,1,9,14,15,16,31,63,127,255,256,65280,65535,65536,131071,131072,131087,261903,262143)){
  $value=Value $id $data
  foreach($incoming in $ammo){
   $inventory=New-Inventory 'bag' (,@(0,$value,1));$capacity=$inventory.GetSlotProcessCapacity(0,[int]$incoming);$calls=@()
   foreach($processCount in @(-1,0,1,2)){
    $slots=Read-Field $inventory 'm_slots';$slots[0].Value=$value;$slots[0].Count=1
    [int]$processedValue=0;[int]$processedCount=0;$errorText=$null
    try{$inventory.ProcessSlotItems(0,[int]$incoming,7,$processCount,[ref]$processedValue,[ref]$processedCount)}catch{$errorText=$_.Exception.GetBaseException().Message}
    $calls+=,[ordered]@{process_count=$processCount;value=$processedValue;count=$processedCount;target_value=$inventory.GetSlotValue(0);target_count=$inventory.GetSlotCount(0);error=$errorText}
   }
   $probes+=,[ordered]@{target=$value;incoming=[int]$incoming;capacity=$capacity;calls=$calls}
  }
 }
}
$cases=@()
foreach($kind in @('bag','creative','table','chest','furnace')){
 foreach($weapon in @(@(191,192),@((Value 200 15),(Value 192 5)),@(212,109))){
  foreach($single in @($false,$true)){
   $name="$kind-$($weapon[0])-single-$single";$source=New-Inventory 'bag' (,@(0,$weapon[1],5));$target=New-Inventory $kind (,@(1,$weapon[0],1));$frames=@()
   foreach($op in @(@('drag',0,1,$single),@('drag',0,1,$single),@('move',0,1,1))){
    $capacity=$target.GetSlotProcessCapacity([int]$op[2],$source.GetSlotValue([int]$op[1]));$result=$null;$errorText=$null
    try{if($op[0]-eq'drag'){$mode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($op[3]){'SingleItem'}else{'AllItems'}));$result=$drag.Invoke($widget,@($source,[int]$op[1],$mode,$target,[int]$op[2]))}else{$result=$move.Invoke($widget,@($source,[int]$op[1],$target,[int]$op[2],[int]$op[3]))}}catch{$errorText=$_.Exception.GetBaseException().Message}
    $frames+=,[ordered]@{op=$op;capacity=$capacity;result=$result;error=$errorText;source=(Slots $source);target=(Slots $target)}
   }
   $cases+=,[ordered]@{name=$name;source_kind='bag';target_kind=$kind;source_initial=,@(0,$weapon[1],5);target_initial=,@(1,$weapon[0],1);frames=$frames}
  }
 }
}
foreach($creative in @($false,$true)){
 $sourceKind=if($creative){'creative'}else{'bag'}
 foreach($targetSlot in @(1,26)){
  $source=New-Inventory $sourceKind (,@(0,192,5));$target=New-Inventory 'creative' (,@($targetSlot,191,1));$frames=@()
  foreach($single in @($false,$true)){
   $capacity=$target.GetSlotProcessCapacity($targetSlot,$source.GetSlotValue(0));$mode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($single){'SingleItem'}else{'AllItems'}))
   $result=$drag.Invoke($widget,@($source,0,$mode,$target,$targetSlot));$frames+=,[ordered]@{single=$single;capacity=$capacity;result=$result;source=(Slots $source);target=(Slots $target)}
  }
  $cases+=,[ordered]@{name="creative-priority-$sourceKind-$targetSlot";source_kind=$sourceKind;target_kind='creative';source_initial=,@(0,192,5);target_initial=,@($targetSlot,191,1);target_slot=$targetSlot;frames=$frames}
 }
}
function Recipe-Table([int]$result){
 $recipe=@($game.GetType('Game.CraftingRecipesManager').GetProperty('Recipes').GetValue($null)|Where-Object{$_.ResultValue-eq$result})[0]
 if(!$recipe){throw "Missing actual registered result $result"};$initial=@()
 for($i=0;$i-lt9;$i++){
  if(!$recipe.Ingredients[$i]){continue};$parts=$recipe.Ingredients[$i].Split(':');$id=0
  for($j=1;$j-lt1024;$j++){if($blocks[$j].CraftingId-eq$parts[0]){$id=$j;break}}
  $data=if($parts.Length-gt1){[int]$parts[1]}else{0};$initial+=,@($i,(Value $id $data),1)
 }
 $table=New-Inventory 'table' $initial;$table.GetType().GetMethod('UpdateCraftingResult',$flags).Invoke($table,@())|Out-Null
 if($table.GetSlotValue(9)-ne$result){throw "Actual recipe result mismatch $result"}
 return ,@($table,$initial)
}
$edges=@()
foreach($name in @('furnace-fuel-target','virtual-bow-result-target','invalid-bow-stack-target','virtual-arrow-source-batch')){
 $source=New-Inventory 'bag' (,@(0,192,5));$sourceIndex=0;$targetIndex=1;$initial=$null
 switch($name){
  'furnace-fuel-target'{$target=New-Inventory 'furnace' (,@(2,191,1));$targetIndex=2}
  'virtual-bow-result-target'{$pair=Recipe-Table 191;$target=$pair[0];$initial=$pair[1];$targetIndex=9}
  'invalid-bow-stack-target'{$target=New-Inventory 'bag' (,@(1,191,2))}
  'virtual-arrow-source-batch'{$pair=Recipe-Table 192;$source=$pair[0];$initial=$pair[1];$sourceIndex=9;$target=New-Inventory 'bag' (,@(1,191,1))}
 }
 $before=[ordered]@{source=(Slots $source);target=(Slots $target)};$result=$null;$errorText=$null
 try{$result=$drag.Invoke($widget,@($source,$sourceIndex,[Enum]::Parse($game.GetType('Game.DragMode'),'AllItems'),$target,$targetIndex))}catch{$errorText=$_.Exception.GetBaseException().Message}
 $edges+=,[ordered]@{name=$name;recipe_materials=$initial;before=$before;result=$result;error=$errorText;after=[ordered]@{source=(Slots $source);target=(Slots $target)}}
}
$courses=@()
$initial=@(@(0,192,5),@(1,$blocks[191].SetDamage(191,37),1),@(2,(Value 192 5),5),@(3,$blocks[200].SetDamage((Value 200 15),19),1),@(4,109,5),@(5,205,5),@(6,$blocks[212].SetDamage((Value 212 4),23),1),@(10,(Value 214 1),5))
foreach($creative in @($false,$true)){
 $inventory=New-Inventory $(if($creative){'creative'}else{'bag'}) $initial;$frames=@([ordered]@{op='initial';slots=(Slots $inventory)})
 foreach($pair in @(@(0,1),@(2,3),@(4,6),@(5,6),@(10,6))){
  $result=$drag.Invoke($widget,@($inventory,[int]$pair[0],[Enum]::Parse($game.GetType('Game.DragMode'),'AllItems'),$inventory,[int]$pair[1]))
  $frames+=,[ordered]@{op=$pair;result=$result;slots=(Slots $inventory)}
 }
 $courses+=,[ordered]@{creative=$creative;initial=$initial;frames=$frames}
}
$doc=[ordered]@{format='ITEM-PROCESSING24/1';assemblies=$hashes;handlers=$handlers;scope='Actual registered Bow/Crossbow/Musket processing capacity, ComponentInventoryBase.ProcessSlotItems and private InventorySlotWidget drag/move. Actual subsystem constructors supply supported ammo arrays. Controlled real inventory components; explicit empty other behaviors, no entity Load/physical input/aim/projectile claim. Sounds volume zero. Creative slot 26 is an explicit controlled catalog entry, not a catalog ordering probe. Edge recipes are actual registered recipes. Courses execute the same owned-inventory load sequence as native acceptance.';probes=$probes;cases=$cases;edges=$edges;courses=$courses}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 32 -Compress))
$bytes=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='ITEM-PROCESSING24/1';sha256=(Get-FileHash $file).Hash.ToLowerInvariant();probes=$probes.Count;calls=4*$probes.Count;cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;edges=$edges.Count;course_frames=12}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 8))
Write-Host (ConvertTo-Json $manifest -Compress)
