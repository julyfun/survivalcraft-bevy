[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/clothing24'),[switch]$SetupOnly)
$clothingSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$clothingType=$game.GetType('Game.ComponentClothing');$slotType=$game.GetType('Game.ClothingSlot')
function Setup-Clothing{
 $script:clothing=New-ObjectOf 'Game.ComponentClothing';$script:clothingBody=New-ObjectOf 'Game.ComponentBody';Set-Property $clothingBody 'Density' ([single]0.8);Set-Field $clothing $([string]'m_componentBody') $clothingBody
 $dictionary=Read-Field $clothing 'm_clothes';foreach($slot in 0..3){$dictionary.Add([Enum]::ToObject($slotType,$slot),[Collections.Generic.List[int]]::new())}
 Set-Property $clothing 'SteedMovementSpeedFactor' ([single]1);Set-Property $clothing 'LeastInsulatedSlot' ([Enum]::ToObject($slotType,3))
}
function Clothing-Snapshot{
 $layers=@();foreach($s in 0..3){$layers+=,@($clothing.GetClothes([Enum]::ToObject($slotType,$s)))}
 return [ordered]@{layers=$layers;insulation=$clothing.Insulation;least=[int]$clothing.LeastInsulatedSlot;steed=$clothing.SteedMovementSpeedFactor;density=$clothingBody.Density;applied=(Read-Field $clothing 'm_densityModifierApplied')}
}
if($clothingSetupOnly){return}
$metadata=@();foreach($c in $game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null)){$metadata+=,[ordered]@{index=$c.Index;display_index=$c.DisplayIndex;name=$c.DisplayName;slot=[int]$c.Slot;armor=$c.ArmorProtection;sturdiness=$c.Sturdiness;insulation=$c.Insulation;movement=$c.MovementSpeedFactor;steed=$c.SteedMovementSpeedFactor;density=$c.DensityModifier;outer=$c.IsOuter;dye=$c.CanBeDyed;layer=$c.Layer;level=$c.PlayerLevelRequired;impact=$c.ImpactSoundsFolder}}
[xml]$clothingXml=[IO.File]::ReadAllText((Join-Path $root 'assets/imported/Clothes.xml'));foreach($c in $metadata){$node=$clothingXml.Clothes.ClothingData|Where-Object{[int]$_.Index-eq$c.index};$c['texture']=[string]$node.TextureName+'.png';$hashes[$c.texture]=(Get-FileHash (Join-Path $root ('assets/imported/'+$c.texture))).Hash.ToLowerInvariant()}
$starter=@();$make=$game.GetType('Game.PlayerData').GetMethod('MakeClothingValue',$sf)
# Default built-in Male1 initial-spawn branch in PlayerData.SpawnPlayer. Respawn
# and other skins/classes remain separate entry points, rather than guessed variants.
foreach($slot in @(@(@(32,0)),@(@(37,0),@(1,9)),@(@(0,12)),@(@(26,6),@(29,0)))){$vs=@();$pending=@();foreach($pair in $slot){if($pair-is[Array]){$vs+=,[int]$make.Invoke($null,@([int]$pair[0],[int]$pair[1]))}else{$pending+=,$pair;if($pending.Count-eq2){$vs+=,[int]$make.Invoke($null,@([int]$pending[0],[int]$pending[1]));$pending=@()}}};$starter+=,$vs}
Setup-Clothing;for($slot=0;$slot-lt4;$slot++){$clothingType.GetMethod('SetClothes').Invoke($clothing,@([Enum]::ToObject($slotType,$slot),[int[]]$starter[$slot]))|Out-Null};$starterState=Clothing-Snapshot
$nutrition=@();foreach($b in $blocks){$nutrition+=,[single]$b.GetNutritionalValue($b.BlockIndex)}
$cases=@();$process=$clothingType.GetMethod('ProcessSlotItems');$set=$clothingType.GetMethod('SetClothes');$random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217))
foreach($mode in 0..2){
 Setup-Clothing;$frames=@();$ops=@()
 if($mode-eq0){
  foreach($c in $metadata){foreach($slot in 0..3){$ops+=,@('capacity',$slot,(203-bor($c.index-shl14)))};$ops+=,@('process',(($c.slot+1)%4),(203-bor($c.index-shl14)),1,1);$ops+=,@('remove',$c.slot,1)}
  foreach($id in 0..1023){$ops+=,@('capacity',($id%4),$id)}
 }elseif($mode-eq1){
  foreach($s in 0..3){foreach($c in @($metadata|Where-Object{$_.slot-eq$s}|Sort-Object layer,index)){$ops+=,@('process',$s,(203-bor($c.index-shl14)),1,1)};$ops+=,@('remove',$s,0);$ops+=,@('remove',$s,2);foreach($c in @($metadata|Where-Object{$_.slot-eq$s})){$ops+=,@('remove',$s,1)}}
 }else{
  for($i=0;$i-lt1500;$i++){
   $s=$random.Int(0,3);$c=$metadata[$random.Int(0,$metadata.Count-1)];$v=203-bor(($c.index-bor($random.Int(0,15)-shl12)-bor($random.Int(0,15)-shl8))-shl14)
   switch($random.Int(0,4)){0{$ops+=,@('remove',$s,$random.Int(0,2))}1{$ops+=,@('set',$s,$v)}2{$ops+=,@('process',$s,$v,$random.Int(1,3),$random.Int(0,2))}default{$ops+=,@('capacity',$s,$v)}}
  }
 }
 foreach($op in $ops){$result=$null;switch($op[0]){
  'capacity'{$result=@($clothing.GetSlotCapacity([int]$op[1],[int]$op[2]),$clothing.GetSlotProcessCapacity([int]$op[1],[int]$op[2]),$clothing.GetSlotValue([int]$op[1]),$clothing.GetSlotCount([int]$op[1]))}
  'process'{$args=[object[]]@([int]$op[1],[int]$op[2],[int]$op[3],[int]$op[4],[int]0,[int]0);$process.Invoke($clothing,$args)|Out-Null;$result=@($args[4],$args[5])}
  'remove'{$result=$clothing.RemoveSlotItems([int]$op[1],[int]$op[2])}
  'set'{$set.Invoke($clothing,@([Enum]::ToObject($slotType,[int]$op[1]),[int[]]@([int]$op[2])))|Out-Null}
 }$frames+=,[ordered]@{op=$op;result=$result;state=(Clothing-Snapshot)}}
 $cases+=,[ordered]@{name="inventory_$mode";frames=$frames};Write-Host "Exported original clothing inventory ${mode}: $($frames.Count) operations"
}
$doc=[ordered]@{format='CLOTHING24/1';assemblies=$hashes;scope='Actual ClothingBlock metadata and ComponentClothing SetClothes/inventory methods; explicitly includes direct unchecked processing separately from capacity guards. No original methods patched.';metadata=$metadata;nutrition=$nutrition;starter=$starterState;cases=$cases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();garments=$metadata.Count;operations=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
$runtimeFile=Join-Path $root 'src/data/clothing24.json';$runtimeDoc=[ordered]@{metadata=$metadata;nutrition=$nutrition;starter=$starter};$text=ConvertTo-Json -InputObject $runtimeDoc -Depth 12 -Compress;if(!(Test-Path $runtimeFile)-or[IO.File]::ReadAllText($runtimeFile)-cne$text){[IO.File]::WriteAllText($runtimeFile,$text)}
