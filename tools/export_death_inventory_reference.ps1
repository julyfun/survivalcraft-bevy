[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/death-inventory-reference'))
$ErrorActionPreference='Stop'
trap { Write-Host $_.ScriptStackTrace; Write-Host $_.Exception.GetBaseException().ToString(); throw }
. (Join-Path $PSScriptRoot 'export_health_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$orders=Get-Content (Join-Path $root 'target/death-inventory-order/reference.json') -Raw|ConvertFrom-Json
$sourceSlot=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Base-Inventory([string]$type,[int]$count,$initial,[int]$seed){
 $inv=New-ObjectOf $type;Set-Field $inv 'm_entity' $entity;$slots=Read-Field $inv 'm_slots'
 for($i=0;$i-lt$count;$i++){$slots.Add([Activator]::CreateInstance($sourceSlot))}
 foreach($s in $initial){$slots[$s[0]].Value=[int]$s[1];$slots[$s[0]].Count=[int]$s[2]}
 Set-Field $inv 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 return $inv
}
function Slots($inv){$rows=@();for($i=0;$i-lt$inv.SlotsCount;$i++){$rows+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i))};return ,$rows}
function Items {return ,@($clothingPicks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=(V $_.Position);velocity=(V $_.Velocity)}})}
$cases=@()
foreach($template in $orders.cases){foreach($mode in 0..5){foreach($empty in @($false,$true)){
 Setup-Health @{template='Player';player=$true;health=1;invulnerable=($mode-eq0)}
 $clothingInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode)
 $project=Read-Field $clothingPicks 'm_project';$entity=Read-Field $h 'm_entity';Set-Field $entity 'm_project' $project
 $normalInitial=$(if($empty){@()}else{@(@(0,9,7),@(10,3,4),@(25,(37-bor(7-shl14)),1))})
 $normal=Base-Inventory 'Game.ComponentInventory' 26 $normalInitial 42
 $table=Base-Inventory 'Game.ComponentCraftingTable' 6 @(@(0,9,5),@(5,90,1)) 77
 Set-Field $table 'm_craftingGridSize' ([int]2)
 $creative=New-ObjectOf 'Game.ComponentCreativeInventory';Set-Field $creative 'm_entity' $entity;Set-Property $creative 'OpenSlotsCount' ([int]26)
 $open=Read-Field $creative 'm_slots';foreach($i in 0..25){$open.Add([int]0)};$creative.AddSlotItems(0,3,1);$creative.AddSlotItems(5,89,1)
 $furniture=New-ObjectOf 'Game.ComponentFurnitureInventory';Set-Field $furniture 'm_entity' $entity
 foreach($pair in @(@(0,@(32,30)),@(1,@(37,1)),@(2,@(0)),@(3,@(26,27)))){
  $values=[int[]]@($pair[1]|ForEach-Object{203-bor($_-shl14)});$clothing.SetClothes([Enum]::ToObject($slotType,[int]$pair[0]),$values)
 }
 $components=Read-Field $entity 'm_components';$components.Add($clothingPlayer)
 $byType=@{'Game.ComponentFurnitureInventory'=$furniture;'Game.ComponentClothing'=$clothing;'Game.ComponentInventory'=$normal;'Game.ComponentCraftingTable'=$table;'Game.ComponentCreativeInventory'=$creative}
 foreach($type in $template.inventory_order){$component=$byType[$type];Set-Field $component 'm_entity' $entity;$components.Add($component)}
 $components.Add($h)
 $table.GetType().GetMethod('UpdateCraftingResult',$flags).Invoke($table,@())|Out-Null
 Set-Property $metaMiner 'Inventory' $(if($mode-eq0){$creative}else{$normal})
 $initial=[ordered]@{normal=(Slots $normal);creative=(Slots $creative);table=(Slots $table);clothes=(Clothing-Snapshot)}
 Set-Field $h 'm_lastHealth' ([single]1);Set-Field $clothingClock 'm_gameTime' ([double]100);Set-Field $clothingClock 'm_gameTimeDelta' ([single]0)
 Set-Property $clothingInfo 'TotalElapsedGameTime' ([double]100);Set-Property $clothingInfo 'TotalElapsedGameTimeDelta' ([single]0)
 $h.Injure([single]1,$null,$true,'Choked')
 # KillParticleSystem consumes the first new Random; clothing consumes the next.
 $counter=$game.GetType('Game.Random').GetField('m_counter',$sf);$counter.SetValue($null,[int]42)
 $h.Update([single]0)
 $first=Items;$after=[ordered]@{normal=(Slots $normal);creative=(Slots $creative);table=(Slots $table);clothes=(Clothing-Snapshot)}
 $rng=[ordered]@{normal=(Read-Field $normal 'm_random').State;table=(Read-Field $table 'm_random').State;global_counter=$counter.GetValue($null)}
 $h.Update([single]0);$second=Items
 $cases+=,[ordered]@{template=$template.template;mode=$mode;normal_empty=$empty;active=$(if($mode-eq0){'creative'}else{'normal'});order=$template.inventory_order;normal_seed=42;table_seed=77;clothing_seed=43;initial=$initial;after=$after;drops=$first;second_drops=$second;random=$rng;health=$h.Health;cause=$h.CauseOfDeath;death_time=$h.DeathTime;particles=(Read-Field $clothingParticles 'm_particleSystems').Count}
}}}
$doc=[ordered]@{format='DEATH-INVENTORY24/1';assemblies=$hashes;scope='Actual Health.Injure(ignore invulnerability), Health.Update and Entity.FindComponents<IInventory> with five actual inventory types in independently executed player-template order; actual removal, pickables, crafting result refresh and no-op creative/furniture. Explicit prior health/body/project and active-inventory context, seeded component RNG and global Random counter. No full entity Load, original scheduler or PlayerData respawn claimed.';order_assemblies=$orders.assemblies;cases=$cases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file)
$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);try{$zip.Write($raw)}finally{$zip.Dispose();$stream.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;drops=($cases|ForEach-Object{$_.drops.Count}|Measure-Object -Sum).Sum}) -Depth 8))
Write-Host "Executed $($cases.Count) original death/inventory cases."
