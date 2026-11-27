# Execute the packaged ComponentFurnace and its real recipe manager without a GPU.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/furnace24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$fuel=@();for($i=0;$i-lt1024;$i++){
 $b=$blocks[$i]
 if($b.FuelHeatLevel-gt0-and($b.GetType().GetMethod('GetExplosionPressure').DeclaringType.FullName-ne'Game.Block'-or$b.GetType().GetMethod('GetExplosionIncendiary').DeclaringType.FullName-ne'Game.Block')){throw "Fuel $i needs data-dependent explosion metadata"}
 $fuel+=,[ordered]@{heat=$b.FuelHeatLevel;duration=$b.FuelFireDuration;pressure=$b.GetExplosionPressure($i);incendiary=$b.GetExplosionIncendiary($i)}
}
$clothing=@($game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null)|ForEach-Object{[ordered]@{index=$_.Index;can_dye=$_.CanBeDyed}})
$metadata=[ordered]@{format='FU24/1';assemblies=$hashes;fuels=$fuel;clothing=$clothing}
[IO.File]::WriteAllText((Join-Path $root 'src/data/furnace24.json'),(ConvertTo-Json -InputObject $metadata -Depth 12 -Compress))
Write-Host 'Exported actual original fuel metadata'
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subList=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$terrain=New-ObjectOf 'Game.SubsystemTerrain';$cells=New-ObjectOf 'Game.Terrain';Set-Property $terrain 'Terrain' $cells
$updater=New-Blank 'Game.TerrainUpdater';Set-Field $updater 'm_terrain' $cells;Set-Property $terrain 'TerrainUpdater' $updater
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
for($i=0;$i-lt1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)}
Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $terrain 'm_subsystemBlockBehaviors' $behaviors
$explosions=New-ObjectOf 'Game.SubsystemExplosions';Set-Field $explosions 'm_subsystemBodies' (New-ObjectOf 'Game.SubsystemBodies');$players=New-ObjectOf 'Game.SubsystemPlayers'
$picks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $picks 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo')
foreach($sub in @($terrain,$behaviors,$explosions,$players,$picks)){$subList.Add($sub);Set-Field $sub 'm_project' $project}
Set-Field $project 'm_subsystems' $subList
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
$be=New-ObjectOf 'Game.ComponentBlockEntity';Set-Property $be 'Coordinates' ([Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]0,[int]65,[int]0)))
# The source FindInteractingPlayer returns null: direct matching probes separately cover levels.
$chunk=$cells.AllocateChunk(0,0);$valid=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$furnaceType=$game.GetType('Game.ComponentFurnace');$save=$furnaceType.GetMethod('Save',$flags);$load=$furnaceType.GetMethod('Load',$flags)
$vdType=$entities.GetType('TemplatesDatabase.ValuesDictionary')
function New-Furnace($size,$initial){
 $inv=New-ObjectOf 'Game.ComponentFurnace';Set-Field $inv 'm_entity' $entity;$slots=Read-Field $inv 'm_slots'
 for($i=0;$i-lt($size+3);$i++){$slots.Add([Activator]::CreateInstance($slotType))}
 foreach($s in $initial){$slots[$s[0]].Value=[int]$s[1];$slots[$s[0]].Count=[int]$s[2]}
 Set-Field $inv 'm_subsystemTerrain' $terrain;Set-Field $inv 'm_subsystemExplosions' $explosions;Set-Field $inv 'm_componentBlockEntity' $be
 Set-Field $inv 'm_furnaceSize' ([int]$size);Set-Field $inv 'm_updateSmeltingRecipe' $true
 Set-Field $inv 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 return $inv
}
function Snapshot($inv){
 $slots=@();$raw=@();for($i=0;$i-lt$inv.SlotsCount;$i++){$slots+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i));$raw+=,@((Read-Field $inv 'm_slots')[$i].Value,(Read-Field $inv 'm_slots')[$i].Count)}
 $r=Read-Field $inv 'm_smeltingRecipe';$match=if($r){[ordered]@{result=$r.ResultValue;count=$r.ResultCount;remains=$r.RemainsValue;remains_count=$r.RemainsCount;heat=$r.RequiredHeatLevel;level=$r.RequiredPlayerLevel}}else{$null}
 $queued=@((Read-Field $explosions 'm_queuedExplosions')|ForEach-Object{[ordered]@{pressure=$_.Pressure;incendiary=$_.IsIncendiary}})
 [ordered]@{slots=$slots;raw=$raw;fire=(Read-Field $inv 'm_fireTimeRemaining');heat=$inv.HeatLevel;progress=$inv.SmeltingProgress;recipe=$match;update=(Read-Field $inv 'm_updateSmeltingRecipe');cell=$cells.GetCellValue(0,65,0);explosions=$queued}
}
$cases=@(
 @{name='iron_two_batches';size=2;initial=@(@(0,249,2),@(2,22,2));ops=,@('ticks',410)},
 @{name='wood_weak_fuel';size=2;initial=@(@(0,249,1),@(2,9,2));ops=,@('ticks',240)},
 @{name='sand_glass';size=2;initial=@(@(1,7,3),@(2,22,1));ops=,@('ticks',610)},
 @{name='output_blocked';size=2;initial=@(@(0,249,3),@(2,22,2),@(3,9,1));ops=@(@('ticks',20),@('remove',3,1),@('ticks',205),@('add',3,40,1),@('ticks',205))},
 @{name='output_full';size=2;initial=@(@(0,249,3),@(2,22,2),@(3,40,40));ops=@(@('ticks',10),@('remove',3,2),@('ticks',410))},
 @{name='withdraw_stops_wastes_burn';size=2;initial=@(@(0,249,3),@(2,22,2));ops=@(@('ticks',100),@('remove',0,3),@('ticks',1),@('add',0,249,1),@('ticks',205))},
 @{name='fuel_withdraw_keeps_static_progress';size=2;initial=@(@(0,249,2),@(2,22,3));ops=@(@('ticks',80),@('remove',2,1),@('ticks',130))},
 @{name='reload_resets_progress';size=2;initial=@(@(0,249,3),@(2,22,2));ops=@(@('ticks',100),@('reload'),@('ticks',205))},
 @{name='result_remains_are_storage';size=2;initial=@();ops=@(@('add',3,9,2),@('add',4,21,3),@('add',2,3,1),@('remove',3,1),@('ticks',3))},
 @{name='dye_carpet';size=2;initial=@(@(0,208,3),@(1,(129-bor(1-shl14)),3),@(2,22,3));ops=@(@('ticks',90),@('add',4,90,0),@('ticks',210))},
 @{name='undye_carpet';size=2;initial=@(@(0,(208-bor(1-shl14)),2),@(1,128,2),@(2,22,2));ops=,@('ticks',410)},
 @{name='dye_clothes';size=2;initial=@(@(0,(203-bor(32-shl14)),1),@(1,(129-bor(2-shl14)),1),@(2,22,1));ops=,@('ticks',210)},
 @{name='drop_all';size=2;initial=@(@(0,249,1),@(2,22,2),@(4,90,1));ops=@(@('ticks',40),@('drop'),@('ticks',2))}
)
foreach($r in $game.GetType('Game.CraftingRecipesManager').GetProperty('Recipes').GetValue($null)){
 if($r.RequiredHeatLevel-le0){continue};$used=@($r.Ingredients|Where-Object{$_});if($used.Count-gt2){continue}
 $initial=@();$i=0;foreach($s in $used){$p=$s.Split(':');$id=0;for($j=0;$j-lt1024;$j++){if($blocks[$j].CraftingId-eq$p[0]){$id=$j;break}};if(!$id){throw "Unknown ingredient $s"};$d=if($p.Length-gt1){[int]$p[1]}else{0};$initial+=,@($i,($id-bor($d-shl14)),1);$i++}
 $initial+=,@(2,22,1);$cases+=@{name="recipe_$($cases.Count)";size=2;initial=$initial;ops=,@('ticks',205)}
}
foreach($i in 0..1023){if($fuel[$i].heat-gt0){$cases+=@{name="fuel_$i";size=2;initial=@(@(0,7,2),@(2,$i,20));ops=,@('ticks',410)}}}
$cases+=@{name='switch_to_weaker_fuel_without_recipe_update';size=2;initial=@(@(0,249,3),@(2,103,1));ops=@(@('ticks',170),@('add',2,9,2),@('ticks',250))}
$cases+=@{name='one_input';size=1;initial=@(@(0,7,1),@(1,22,1));ops=,@('ticks',205)}
$cases+=@{name='three_inputs_reject_extra';size=3;initial=@(@(0,7,1),@(2,7,1),@(3,22,1));ops=@(@('ticks',10),@('remove',2,1),@('ticks',205))}
$mixed=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217))
foreach($size in 1..3){
 $ops=@();$items=@(0,3,7,9,21,22,39,40,90,91,103,105,128,129,208,249)
 for($n=0;$n-lt500;$n++){
  switch($mixed.Int(0,5)){
   0 {$ops+=,@('add',$mixed.Int(0,$size+4),$items[$mixed.Int(0,$items.Count-1)],$mixed.Int(0,45))}
   1 {$ops+=,@('remove',$mixed.Int(0,$size+4),$mixed.Int(0,90))}
   2 {$ops+=,@('ticks',$mixed.Int(1,12))}
   3 {$ops+=,@('ticks',$mixed.Int(1,4))}
   4 {$ops+=,@('reload')}
   5 {$ops+=,@('drop')}
  }
 }
 $cases+=@{name="mixed_$size";size=$size;initial=@();ops=$ops}
}
$rows=@();$frameCount=0
foreach($case in $cases){
 $inv=New-Furnace $case.size $case.initial;$cells.SetCellValueFast(0,65,0,(64-bor(3-shl14)));(Read-Field $explosions 'm_queuedExplosions').Clear();(Read-Field $picks 'm_pickables').Clear()
 $initial=Snapshot $inv;$frames=@()
 foreach($op in $case.ops){
  $repeat=if($op[0]-eq'ticks'){[int]$op[1]}else{1}
  for($n=0;$n-lt$repeat;$n++){
   $result=$null;$errorText=$null;$record=$op
   try{switch($op[0]){
    'ticks' {$chunk.State=$valid;$inv.Update([single](1.0/30));$record=@('tick',[single](1.0/30))}
    'add' {$inv.AddSlotItems([int]$op[1],[int]$op[2],[int]$op[3]);$result=$true}
    'remove' {$result=$inv.RemoveSlotItems([int]$op[1],[int]$op[2])}
    'drop' {$inv.DropAllItems((Vec3 .5 65.5 .5));$result=$true}
    'reload' {
     $values=[Activator]::CreateInstance($vdType);$save.Invoke($inv,@($values,$null))|Out-Null;$values.SetValue('SlotsCount',[int]($case.size+3))
     $inv=New-ObjectOf 'Game.ComponentFurnace';Set-Field $inv 'm_entity' $entity
     # Load must find the original ComponentBlockEntity through Entity.FindComponent.
     (Read-Field $entity 'm_components').Clear();(Read-Field $entity 'm_components').Add($be)
     $load.Invoke($inv,@($values,$null))|Out-Null;(Read-Field $entity 'm_components').Clear();$result=$true
    }
   }}catch{$errorText=$_.Exception.GetBaseException().Message}
   if($errorText-and$op[0]-ne'add'){throw "$($case.name) $errorText"}
   $frames+=,[ordered]@{op=$record;result=$result;error=$errorText;state=(Snapshot $inv)};$frameCount++
  }
 }
 $rows+=,[ordered]@{name=$case.name;size=$case.size;initial=$initial;frames=$frames}
 Write-Host "Exported original furnace $($case.name)"
}
$find=$game.GetType('Game.CraftingRecipesManager').GetMethod('FindMatchingRecipe',$sf)
function Probe($a,$b,$heat){
 $grid=[int[]]::new(9);$grid[0]=$a;$grid[1]=$b;$ingredients=[string[]]::new(9)
 for($i=0;$i-lt2;$i++){$ingredients[$i]=$blocks[$grid[$i]-band1023].CraftingId+':'+($grid[$i]-shr14)}
 $r=$find.Invoke($null,@($terrain,$ingredients,[single]$heat,[single]1))
 $expected=if($r){[ordered]@{result=$r.ResultValue;count=$r.ResultCount;remains=$r.RemainsValue;remains_count=$r.RemainsCount;heat=$r.RequiredHeatLevel;level=$r.RequiredPlayerLevel}}else{$null}
 [ordered]@{grid=$grid;heat=$heat;level=1;expected=$expected}
}
$probes=@()
foreach($c in 0..15){foreach($paint in 0..15){foreach($damage in @(0,239,240,1023)){
 $paintValue=$blocks[129].SetDamage((129-bor($paint-shl14)),$damage)
 $probes+=,(Probe (208-bor($c-shl14)) $paintValue 1)
}};$probes+=,(Probe (208-bor($c-shl14)) 128 1)}
foreach($cloth in $clothing){foreach($c in @(0,1,8,15)){foreach($paint in 0..15){
 $v=$blocks[203].SetDamage((203-bor(($cloth.index-bor($c-shl12))-shl14)),5)
 $probes+=,(Probe $v (129-bor($paint-shl14)) 1)
};$probes+=,(Probe (203-bor(($cloth.index-bor($c-shl12))-shl14)) 128 1)}}
Write-Host "Exported $($probes.Count) original dynamic recipe probes"
$capacityFurnace=New-Furnace 2 @();$capacities=@()
# Read the retained canonical catalog, generated by the original creative component.
$values=@(0..1023)+@((Get-Content (Join-Path $root 'src/data/creative24.json') -Raw|ConvertFrom-Json).entries|ForEach-Object{$_.value})
foreach($value in $values){$caps=@();foreach($i in 0..6){$caps+=,$capacityFurnace.GetSlotCapacity($i,[int]$value)};$capacities+=,[ordered]@{value=$value;slots=$caps}}
$result=[ordered]@{format='FU24/1';assemblies=$hashes;cases=$rows;probes=$probes;capacities=$capacities;scope='Actual original ComponentFurnace.Update, slot mutations, initialized manager including dynamic dye recipes, and Save/Load. No player entities (level 1). Terrain ChangeCell and TryExplodeBlock execute unchanged; block behavior callbacks empty, no explosion propagation or GUI.'}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40 -Compress))
$manifest=[ordered]@{format='FU24/1';cases=$rows.Count;operations=$frameCount;probes=$probes.Count;capacity_items=$capacities.Count;assemblies=$hashes;sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))

$raw=[IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json'))
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'reference.json.gz'))
$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$zip.Write($raw,0,$raw.Length)}finally{$zip.Dispose();$stream.Dispose()}
