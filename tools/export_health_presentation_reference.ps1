[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/health24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_health_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Health @{template='Player';player=$true;health=1}
function V($v){return ,@($v.X,$v.Y,$v.Z)}
$camera=New-Blank 'Game.FppCamera';$identity=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null)
Set-Field $camera 'm_projectionMatrix' $identity;Set-Field $camera 'm_viewportMatrix' $identity;Set-Field $camera 'm_viewportSize' (Vec2 1180 720)
$overlay=New-ObjectOf 'Game.ComponentScreenOverlays';$red=@();$color=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@(255,64,0))
foreach($factor in @(0,.01,.010001,.1,.25,.5,.5001,.75,.9,1,1.2,2,4)){
 $renderer=Read-Field $overlay 'm_primitivesRenderer2D';$renderer.Clear();$inner=[single][Math]::Clamp([single]([single]2*([single]$factor-[single]0.5)),[single]0,[single]1)
 try{$overlay.GetType().GetMethod('DrawOverlay',$flags).Invoke($overlay,@($camera,$color,$inner,[single]$factor))|Out-Null;throw 'Expected CPU flush stop'}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw}}
 $vertices=@();foreach($batch in (Read-Field $renderer 'm_allBatches')){for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$vertices+=,[ordered]@{p=(V $v.Position);color=@($v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)}}}
 $red+=,[ordered]@{factor=[single]$factor;inner=$inner;vertices=$vertices}
}
$widget=New-Blank 'Game.GameWidget';$widgets=New-Blank 'Game.SubsystemGameWidgets';Set-Property $widgets 'SubsystemTerrain' $exSub;Set-Property $widget 'SubsystemGameWidgets' $widgets
$death=New-Blank 'Game.DeathCamera';Set-Property $death 'GameWidget' $widget;$positions=@()
foreach($scene in @(@{name='open';boxes=@()},@{name='wall';boxes=,@(2,64,-4,2,72,4,3)},@{name='glass';boxes=,@(-4,65,1,4,69,1,15)},@{name='corner';boxes=@(@(1,64,-4,1,72,4,3),@(-4,64,1,4,72,1,3))})){
 Setup-Thermal @{name='camera';boxes=$scene.boxes;temperature=12;humidity=12;rain=0;season=0};Set-Property $widgets 'SubsystemTerrain' $exSub
 $target=Vec3 .5 66 .5;$point=$death.GetType().GetMethod('FindBestCameraPosition',$flags).Invoke($death,@($target,[single]6))
 $positions+=,[ordered]@{name=$scene.name;boxes=$scene.boxes;target=(V $target);best=(V $point)}
}
# Original inventory/clothing DropAllItems use actual pickable creation and removal.
Setup-Health @{template='Player';player=$true;health=1}
$project=Read-Field $clothingPicks 'm_project';$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
$inv=New-ObjectOf 'Game.ComponentInventory';Set-Field $inv 'm_entity' $entity;Set-Field $inv 'm_visibleSlotsCount' ([int]10)
$inventorySlotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic);$slots=Read-Field $inv 'm_slots'
foreach($i in 0..25){$slots.Add([Activator]::CreateInstance($inventorySlotType))};$inv.AddSlotItems(0,9,7);$inv.AddSlotItems(10,3,4)
Set-Field $inv 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
foreach($pair in @(@(0,@(30)),@(1,@(37,1)),@(2,@(0)),@(3,@(26,27)))){
 $values=[int[]]@($pair[1]|ForEach-Object{203-bor($_-shl14)});$clothing.SetClothes([Enum]::ToObject($slotType,[int]$pair[0]),$values)
}
$initial=Clothing-Snapshot
Set-Field $clothing 'm_entity' $entity
$point=Vec3 .5 65.885 .5;$inv.DropAllItems($point)
$inventoryRandom=(Read-Field $inv 'm_random').State
$game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]42);$clothing.DropAllItems($point)
$drops=@($clothingPicks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=(V $_.Position);velocity=(V $_.Velocity)}})
$creative=New-ObjectOf 'Game.ComponentCreativeInventory';Set-Field $creative 'm_entity' $entity;Set-Property $creative 'OpenSlotsCount' ([int]26)
$creativeSlots=Read-Field $creative 'm_slots';foreach($i in 0..25){$creativeSlots.Add([int]0)};$creative.AddSlotItems(0,9,7);$creative.AddSlotItems(10,3,4)
$creativeBefore=@($creativeSlots);$pickCount=$clothingPicks.Pickables.Count;$creative.DropAllItems($point)
$creativeProbe=[ordered]@{before=$creativeBefore;after=@($creativeSlots);created=($clothingPicks.Pickables.Count-$pickCount)}
$doc=[ordered]@{format='HEALTH-PRESENTATION24/1';assemblies=$hashes;scope='Actual original DrawOverlay vertices before CPU-only GPU flush; actual DeathCamera.FindBestCameraPosition terrain queries; actual Inventory/Clothing.DropAllItems (seed42) with pickables. No original framebuffer or full PlayerData FSM claim.';red=$red;cameras=$positions;creative=$creativeProbe;drops=[ordered]@{initial=$initial;after=(Clothing-Snapshot);items=$drops;inventory_random=$inventoryRandom}}
$file=Join-Path $OutputDirectory 'presentation.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));[IO.File]::WriteAllText((Join-Path $OutputDirectory 'presentation-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();red_cases=$red.Count;camera_cases=$positions.Count;drops=$drops.Count}) -Depth 6))
