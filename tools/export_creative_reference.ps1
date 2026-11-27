# Actual original creative inventory Load, slots, widget moves and category metadata; CPU only.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/creative24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subList=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
for($i=0;$i -lt 1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)}
Set-Field $behaviors 'm_blockBehaviorsByContents' $all;$subList.Add($behaviors);Set-Field $project 'm_subsystems' $subList
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
$values=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('MalePlayer',$true))['CreativeInventory']
if(!$values){throw 'Missing original CreativeInventory template'}
function Creative {
 $inv=New-ObjectOf 'Game.ComponentCreativeInventory';Set-Field $inv 'm_entity' $entity
 $inv.GetType().GetMethod('Load',$flags).Invoke($inv,@($values,$null))|Out-Null
 return $inv
}
$canonical=Creative
$palette=$game.GetType('Game.SubsystemPalette');$terrainType=$game.GetType('Game.SubsystemTerrain')
$colorMethod=$palette.GetMethod('GetColor',$sf,$null,[type[]]@($terrainType,[Nullable[int]]),$null)
$fabricMethod=$palette.GetMethod('GetFabricColor',$sf,$null,[type[]]@($terrainType,[Nullable[int]]),$null)
$paintable=$game.GetType('Game.IPaintableBlock')
$entries=@();for($i=$canonical.OpenSlotsCount;$i -lt $canonical.SlotsCount;$i++){
 $v=$canonical.GetSlotValue($i);$b=$blocks[$v-band1023]
 $tint=@(255,255,255,255)
 if($paintable.IsAssignableFrom($b.GetType())) {
  $index=$paintable.GetMethod('GetPaintColor').Invoke($b,@($v));$c=$colorMethod.Invoke($null,@($null,$index));$tint=@($c.R,$c.G,$c.B,$c.A)
 } elseif(($v-band1023)-eq208) {
  $index=$b.GetType().GetMethod('GetColor',$sf).Invoke($null,@([int]($v-shr14)));$c=$fabricMethod.Invoke($null,@($null,$index));$tint=@($c.R,$c.G,$c.B,$c.A)
 }
 $entries+=,[ordered]@{value=$v;category=$b.GetCategory($v);name=$b.GetDisplayName($null,$v);texture_slot=$b.GetFaceTextureSlot(4,$v);tint=$tint}
}
$categories=@('Terrain','Minerals','Plants','Construction','Items','Tools','Weapons','Clothes','Electrics','Food','Spawner Eggs','Painted','Dyed','Fireworks')
foreach($b in $blocks){foreach($v in $b.GetCreativeValues()){$c=$b.GetCategory($v);if($c-notin$categories){$categories+=,$c}}}
$nonDuplicable=@();for($i=0;$i-lt1024;$i++){if($blocks[$i].IsNonDuplicable){$nonDuplicable+=,$i}}
$metadata=[ordered]@{format='CI24/1';assemblies=$hashes;open_slots=$canonical.OpenSlotsCount;categories=@($categories)+@('Furniture','User');non_duplicable=$nonDuplicable;entries=$entries}
[IO.File]::WriteAllText((Join-Path $root 'src/data/creative24.json'),(ConvertTo-Json -InputObject $metadata -Depth 20 -Compress))
function Snapshot($inv){$slots=@();for($i=0;$i-lt26;$i++){$slots+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i))};return ,$slots}
$widget=New-Blank 'Game.InventorySlotWidget';$move=$widget.GetType().GetMethod('HandleMoveItem',$flags);$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags)
$catalogStart=$canonical.OpenSlotsCount
$wood=($entries|ForEach-Object{$_.value}).IndexOf(9)+$catalogStart
if($wood-lt$catalogStart){throw 'Missing wood creative value'}
$ops=@(@('drag',$wood,0,0),@('remove',0,1),@('remove',0,9998),@('remove',0,9999),@('drag',$wood,0,1),@('add',0,3,0),@('remove',0,0),@('add',25,9,5),@('drag',25,$wood,0),@('drag',$wood,1,0),@('move',1,2,1),@('drag',1,2,0),@('drag',1,2,1),@('add',26,3,1),@('remove',26,9999))
foreach($v in $nonDuplicable){$ops+=,@('add',5,$v,1);$ops+=,@('remove',5,0);$ops+=,@('add',5,$v,9999);$ops+=,@('remove',5,1)}
$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217))
for($i=0;$i-lt2000;$i++){
 $a=$rng.Int(0,$canonical.SlotsCount-1);$b=$rng.Int(0,$canonical.SlotsCount-1)
 switch($rng.Int(0,4)){
  0 {$ops+=,@('drag',$a,$b,$rng.Int(0,1))}
  1 {$ops+=,@('move',$a,$b,$rng.Int(1,9999))}
  2 {$ops+=,@('remove',$rng.Int(0,30),$rng.Int(0,10000))}
  3 {$ops+=,@('add',$rng.Int(0,30),$entries[$rng.Int(0,$entries.Count-1)].value,$rng.Int(0,20))}
  4 {$ops+=,@('capacity',$a,$entries[$rng.Int(0,$entries.Count-1)].value)}
 }
}
$inv=Creative;$frames=@()
foreach($op in $ops){
 $errorText=$null;$result=$null
 try{switch($op[0]){
  'add' {$inv.AddSlotItems([int]$op[1],[int]$op[2],[int]$op[3]);$result=$true}
  'remove' {$result=$inv.RemoveSlotItems([int]$op[1],[int]$op[2])}
  'capacity' {$result=$inv.GetSlotCapacity([int]$op[1],[int]$op[2])}
  'move' {$result=$move.Invoke($widget,@($inv,[int]$op[1],$inv,[int]$op[2],[int]$op[3]))}
  'drag' {$mode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($op[3]){'SingleItem'}else{'AllItems'}));$result=$drag.Invoke($widget,@($inv,[int]$op[1],$mode,$inv,[int]$op[2]))}
 }}catch{$errorText=$_.Exception.GetBaseException().Message}
 $frames+=,[ordered]@{op=$op;result=$result;error=$errorText;slots=(Snapshot $inv)}
}
$result=[ordered]@{format='CI24/1';assemblies=$hashes;scope='Actual ComponentCreativeInventory.Load and inventory/widget methods; block behavior lists empty. Full registered creative order; no furniture subsystem or viewport rendering.';frames=$frames}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 30 -Compress))
$manifest=[ordered]@{format='CI24/1';entries=$entries.Count;operations=$frames.Count;assemblies=$hashes;sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant();catalog_sha256=(Get-FileHash (Join-Path $root 'src/data/creative24.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
Write-Host "Exported $($entries.Count) original creative entries, $($frames.Count) inventory operations"
