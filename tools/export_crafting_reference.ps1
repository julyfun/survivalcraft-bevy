[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/crafting24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
function Recipe($r) {
 if(!$r){return $null}
 return [ordered]@{ingredients=@($r.Ingredients);result=$r.ResultValue;count=$r.ResultCount;remains=$r.RemainsValue;remains_count=$r.RemainsCount;heat=$r.RequiredHeatLevel;level=$r.RequiredPlayerLevel;message=$r.Message;description=$r.Description}
}
$recipes=@($game.GetType('Game.CraftingRecipesManager').GetProperty('Recipes').GetValue($null)|ForEach-Object{Recipe $_})
Write-Host "Initialized $($recipes.Count) actual original recipes"
$data=[ordered]@{format='CR24/1';assemblies=$hashes;recipes=$recipes}
[IO.File]::WriteAllText((Join-Path $root 'src/data/crafting-recipes24.json'),(ConvertTo-Json -InputObject $data -Depth 12 -Compress))
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subList=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$terrain=New-Blank 'Game.SubsystemTerrain';$subList.Add($terrain)
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
for($i=0;$i-lt1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)}
Set-Field $behaviors 'm_blockBehaviorsByContents' $all;$subList.Add($behaviors)
$picks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $picks 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo');$subList.Add($picks)
Set-Field $project 'm_subsystems' $subList
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
$widget=New-Blank 'Game.InventorySlotWidget';$move=$widget.GetType().GetMethod('HandleMoveItem',$flags);$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags)
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$update=$game.GetType('Game.ComponentCraftingTable').GetMethod('UpdateCraftingResult',$flags)
$find=$game.GetType('Game.CraftingRecipesManager').GetMethod('FindMatchingRecipe',$sf)
function Summary($r){if(!$r){return $null};[ordered]@{result=$r.ResultValue;count=$r.ResultCount;remains=$r.RemainsValue;remains_count=$r.RemainsCount;heat=$r.RequiredHeatLevel;level=$r.RequiredPlayerLevel;message=$r.Message}}
function Values($ingredients){
 $values=@();foreach($s in $ingredients){
  if(!$s){$values+=0;continue};$parts=$s.Split(':');$id=0
  for($i=0;$i-lt1024;$i++){if($blocks[$i].CraftingId-eq$parts[0]){$id=$i;break}}
  if(!$id){throw "No original block for $s"}
  $values+=($id-bor($(if($parts.Length-gt1){[int]$parts[1]}else{0})-shl14))
 };return ,$values
}
$probes=@();$serial=0
foreach($r in $recipes){
 $values=Values $r.ingredients
 foreach($flip in @($false,$true)){foreach($shift in @(@(0,0),@(1,1),@(-1,0),@(0,-1))){
  $grid=[int[]]::new(9);for($i=0;$i-lt9;$i++){$x=$(if($flip){2-$i%3}else{$i%3})+$shift[0];$y=[int][Math]::Floor($i/3)+$shift[1];if($x-ge0-and$x-lt3-and$y-ge0-and$y-lt3){$grid[$x+3*$y]=$values[$i]}}
  $ingredients=[string[]]::new(9);for($i=0;$i-lt9;$i++){if($grid[$i]){$ingredients[$i]=$blocks[$grid[$i]-band1023].CraftingId+':'+([uint32]($grid[$i]-band0x7fffffff)-shr14)}}
  $expected=$find.Invoke($null,@($terrain,$ingredients,[single]0,[single]1))
  $probes+=,[ordered]@{recipe=$serial;grid=$grid;heat=0;level=1;expected=(Summary $expected)}
 }}
 foreach($conditions in @(@(0,[Math]::Max(1,$r.level)),@($r.heat,[Math]::Max(1,$r.level)),@($r.heat,[Math]::Max(1,$r.level-0.01)))){
  $ingredients=[string[]]::new(9);for($i=0;$i-lt9;$i++){if($values[$i]){$ingredients[$i]=$blocks[$values[$i]-band1023].CraftingId+':'+($values[$i]-shr14)}}
  $expected=$find.Invoke($null,@($terrain,$ingredients,[single]$conditions[0],[single]$conditions[1]))
  $probes+=,[ordered]@{recipe=$serial;grid=$values;heat=[single]$conditions[0];level=[single]$conditions[1];expected=(Summary $expected)}
 }
 $serial++
}
function New-Inventory($type,$count,$initial){
 $inv=New-ObjectOf $type;Set-Field $inv 'm_entity' $entity;$slots=Read-Field $inv 'm_slots'
 for($i=0;$i-lt$count;$i++){$slots.Add([Activator]::CreateInstance($slotType))}
 foreach($s in $initial){if($s){$slots[$s[0]].Value=[int]$s[1];$slots[$s[0]].Count=[int]$s[2]}}
 return $inv
}
function Slots($inv){$s=@();for($i=0;$i-lt$inv.SlotsCount;$i++){$s+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i))};return ,$s}
$firework=$recipes|Where-Object{$_.heat-eq0-and$_.remains-eq90}|Select-Object -First 1
$fireInputs=@();$v=Values $firework.ingredients;for($i=0;$i-lt9;$i++){if($v[$i]){$fireInputs+=,@($i,$v[$i],1)}}
$cases=@(
 @{name='wood_batch';size=2;table=,@(0,9,5);bag=@();ops=@(@('drag','table',4,'bag',0,1),@('drag','table',4,'bag',0,0),@('remove','table',4,1),@('remove','table',4,4))},
 @{name='partial_output_capacity';size=2;table=,@(0,9,5);bag=,@(0,21,33);ops=@(@('drag','table',4,'bag',0,0),@('drag','table',4,'bag',0,0),@('drag','table',4,'bag',1,0))},
 @{name='withdraw_input';size=2;table=@(@(0,21,3),@(1,21,2),@(2,21,4),@(3,21,5));bag=@();ops=@(@('drag','table',4,'bag',0,0),@('drag','table',0,'bag',1,0),@('drag','bag',1,'table',1,0))},
 @{name='output_and_remains_not_storage';size=2;table=@();bag=,@(0,9,5);ops=@(@('drag','bag',0,'table',4,0),@('drag','bag',0,'table',5,0),@('add','table',4,9,1),@('add','table',5,9,1))},
 @{name='remains_blocked';size=3;table=($fireInputs+(,@(10,91,1)));bag=@();ops=@(@('drag','table',9,'bag',0,0),@('drag','table',10,'bag',1,0),@('drag','table',9,'bag',0,0))},
 @{name='remains_full';size=3;table=($fireInputs+(,@(10,90,1)));bag=@();ops=@(@('remove','table',9,19),@('remove','table',9,20),@('remove','table',10,1),@('remove','table',9,20))},
 @{name='drop_materials_not_virtual_product';size=2;table=,@(0,9,5);bag=@();ops=,@('drop')}
)
$mixed=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217));$items=@(3,9,21,23,27,90,91,52)
foreach($size in @(2,3)) {
 $ops=@();for($n=0;$n-lt1000;$n++){
  $which=if($mixed.Int(0,1)){'table'}else{'bag'};$last=if($which-eq'table'){$size*$size+1}else{25};$index=$mixed.Int(0,$last)
  switch($mixed.Int(0,4)){
   0 {$ops+=,@('add',$which,$index,$items[$mixed.Int(0,$items.Count-1)],$mixed.Int(0,40))}
   1 {$ops+=,@('remove',$which,$index,$mixed.Int(0,99))}
   2 {$to=if($mixed.Int(0,1)){'table'}else{'bag'};$end=if($to-eq'table'){$size*$size+1}else{25};$ops+=,@('drag',$which,$index,$to,$mixed.Int(0,$end),$mixed.Int(0,1))}
   3 {$ops+=,@('drop')}
   4 {$to=if($mixed.Int(0,1)){'table'}else{'bag'};$end=if($to-eq'table'){$size*$size+1}else{25};$ops+=,@('move',$which,$index,$to,$mixed.Int(0,$end),$mixed.Int(0,1))}
  }
 }
 $cases+=@{name="mixed_$size";size=$size;table=@();bag=@();ops=$ops}
}
$rows=@()
foreach($case in $cases){
 $bag=New-Inventory 'Game.ComponentInventory' 26 $case.bag;$table=New-Inventory 'Game.ComponentCraftingTable' ($case.size*$case.size+2) $case.table
 Set-Field $table 'm_craftingGridSize' ([int]$case.size);$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $table 'm_random' $rng
 $update.Invoke($table,@())|Out-Null;(Read-Field $picks 'm_pickables').Clear();$initial=@{bag=(Slots $bag);table=(Slots $table)};$frames=@()
 foreach($op in $case.ops){
  $result=$null;$errorText=$null
  try{
   $source=if($op[1]-eq'bag'){$bag}else{$table}
   switch($op[0]){
    'drag' {$target=if($op[3]-eq'bag'){$bag}else{$table};$mode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($op[5]){'SingleItem'}else{'AllItems'}));$result=$drag.Invoke($widget,@($source,[int]$op[2],$mode,$target,[int]$op[4]))}
    'move' {$target=if($op[3]-eq'bag'){$bag}else{$table};$count=if($op[5]){1}else{$source.GetSlotCount([int]$op[2])};$result=$move.Invoke($widget,@($source,[int]$op[2],$target,[int]$op[4],[int]$count))}
    'remove' {$result=$source.RemoveSlotItems([int]$op[2],[int]$op[3])}
    'add' {$source.AddSlotItems([int]$op[2],[int]$op[3],[int]$op[4]);$result=$true}
    'drop' {$table.DropAllItems((Vec3 0.5 65.5 0.5));$result=$true}
   }
  }catch{$errorText=$_.Exception.GetBaseException().Message}
  $drops=@($picks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;velocity=@($_.Velocity.X,$_.Velocity.Y,$_.Velocity.Z)}})
  $frames+=,[ordered]@{op=$op;result=$result;error=$errorText;bag=(Slots $bag);table=(Slots $table);drops=$drops;random_state=$rng.State}
 }
 $rows+=,[ordered]@{name=$case.name;size=$case.size;initial=$initial;frames=$frames}
 Write-Host "Exported original crafting table $($case.name)"
}
$result=[ordered]@{format='CT24/1';assemblies=$hashes;scope='Actual original initialized recipe manager including all procedural recipes, FindMatchingRecipe, ComponentCraftingTable and widget transfers, and DropAllItems/AddPickable. CPU-tagged model buffers and reference textures only; no GUI, item processing or furniture designs. Table fixture entities have no player, so level 1; direct matching probes cover heat and player levels.';probes=$probes;cases=$rows}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40 -Compress))
$manifest=[ordered]@{format='CT24/1';recipes=$recipes.Count;probes=$probes.Count;cases=$rows.Count;operations=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;assemblies=$hashes;sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
