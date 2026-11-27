[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/clothing24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_clothing_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_clothing.ps1')
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
Setup-ClothingDynamics
$project=$exSub.Project;$subs=Read-Field $project 'm_subsystems';$subs.Add($exBehaviors);Set-Field $exBehaviors 'm_project' $project
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project;Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
$bag=New-ObjectOf 'Game.ComponentInventory';$slotClass=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic);$slots=Read-Field $bag 'm_slots';foreach($n in 0..25){$slots.Add([Activator]::CreateInstance($slotClass))};Set-Field $bag 'm_visibleSlotsCount' ([int]10)
Set-Field $bag 'm_entity' $entity
$widget=New-Blank 'Game.InventorySlotWidget';$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags);$move=$widget.GetType().GetMethod('HandleMoveItem',$flags)
$values=@(14,13,24,2,3,6,18,26,8,27,9,19,23,4,7,25);$initial=@();for($i=0;$i-lt$values.Count;$i++){$v=203-bor($values[$i]-shl14);$bag.AddSlotItems($i,$v,1);$initial+=,@($i,$v,1)}
$ops=@(@(0,48,$false,$false),@(1,49,$false,$false),@(2,50,$false,$false),@(3,51,$false,$false),@(4,48,$false,$false),@(5,49,$false,$false),@(49,18,$false,$false),@(5,51,$true,$false),@(49,19,$false,$true),@(0,50,$true,$true))
$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));for($i=0;$i-lt1200;$i++){if($rng.Bool()){$from=$rng.Int(0,25);$to=48+$rng.Int(0,3)}else{$from=48+$rng.Int(0,3);$to=$rng.Int(0,25)};$ops+=,@($from,$to,$rng.Bool(),$rng.Bool())}
$frames=@();foreach($op in $ops){$from=[int]$op[0];$to=[int]$op[1];$source=if($from-lt26){$bag}else{$clothing};$target=if($to-lt26){$bag}else{$clothing};$si=if($from-lt26){$from}else{$from-48};$ti=if($to-lt26){$to}else{$to-48}
 if($op[3]){$result=$move.Invoke($widget,@($source,[int]$si,$target,[int]$ti,[int]$(if($op[2]){1}else{2147483647})))}else{$result=$drag.Invoke($widget,@($source,[int]$si,[Enum]::Parse($game.GetType('Game.DragMode'),$(if($op[2]){'SingleItem'}else{'AllItems'})),$target,[int]$ti))}
 $inventory=@();foreach($slot in 0..25){$inventory+=,@($bag.GetSlotValue($slot),$bag.GetSlotCount($slot))};$frames+=,[ordered]@{op=$op;result=$result;bag=$inventory;state=(Clothing-Snapshot)}
}
$doc=[ordered]@{format='CLOTHINGTRANSFER24/1';assemblies=$hashes;scope='Unmodified InventorySlotWidget.HandleDragDrop/HandleMoveItem with real ComponentInventory and ComponentClothing. Audio disabled through SoundsVolume=0. Only clothing (no food processing).';initial=$initial;frames=$frames}
$file=Join-Path $OutputDirectory 'transfers.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($bytes);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'transfers-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();operations=$frames.Count}) -Depth 10))
Write-Host "Exported $($frames.Count) actual clothing widget transfers"
