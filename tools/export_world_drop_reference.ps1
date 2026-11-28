[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/worlddrop24'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
$terrain=New-Blank 'Game.SubsystemTerrain';$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
for($i=0;$i-lt1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)};Set-Field $behaviors 'm_blockBehaviorsByContents' $all
$info=New-Blank 'Game.SubsystemGameInfo';Set-Property $info 'TotalElapsedGameTime' ([double]123.5)
$picks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $picks 'm_subsystemGameInfo' $info
foreach($s in @($terrain,$behaviors,$picks)){$subs.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $subs
$game.GetType('Game.GameManager').GetField('m_project',$sf).SetValue($null,$project)
$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
$components=[Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType);Set-Field $entity 'm_components' $components
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
function Inventory([string]$kind){
 if($kind-eq'creative'){
  $inv=New-ObjectOf 'Game.ComponentCreativeInventory';Set-Field $inv 'm_entity' $entity
  $v=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('MalePlayer',$true))['CreativeInventory'];$inv.GetType().GetMethod('Load',$flags).Invoke($inv,@($v,$null))|Out-Null
  $inv.AddSlotItems(0,9,5);return $inv
 }
 if($kind-eq'clothing'){
  $inv=New-ObjectOf 'Game.ComponentClothing';Set-Field $inv 'm_entity' $entity;$body=New-ObjectOf 'Game.ComponentBody';Set-Property $body 'Density' ([single]0.8);Set-Field $inv 'm_componentBody' $body
  $dict=Read-Field $inv 'm_clothes';foreach($s in 0..3){$dict.Add([Enum]::ToObject($game.GetType('Game.ClothingSlot'),$s),[Collections.Generic.List[int]]::new())}
  $inv.SetClothes([Enum]::ToObject($game.GetType('Game.ClothingSlot'),1),[int[]]@((203-bor(37-shl14)),(203-bor(1-shl14))));return $inv
 }
 $name=switch($kind){'table'{'Game.ComponentCraftingTable'}'furnace'{'Game.ComponentFurnace'}'chest'{'Game.ComponentChest'}default{'Game.ComponentInventory'}}
 $inv=New-ObjectOf $name;Set-Field $inv 'm_entity' $entity;$count=switch($kind){'table'{6}'furnace'{5}'chest'{16}default{26}}
 $slots=Read-Field $inv 'm_slots';for($i=0;$i-lt$count;$i++){$slots.Add([Activator]::CreateInstance($slotType))}
 if($kind-eq'table'){Set-Field $inv 'm_craftingGridSize' ([int]2)}
 if($kind-eq'furnace'){Set-Field $inv 'm_furnaceSize' ([int]2);$slots[3].Value=40;$slots[3].Count=7}
 else{$slots[0].Value=9;$slots[0].Count=5}
 if($kind-eq'table'){$inv.GetType().GetMethod('UpdateCraftingResult',$flags).Invoke($inv,@())|Out-Null}
 return $inv
}
function Snapshot($inv){$slots=@();for($i=0;$i-lt$inv.SlotsCount;$i++){$slots+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i))};return ,$slots}
$input=New-ObjectOf 'Game.ComponentInput';$player=New-Blank 'Game.ComponentPlayer';Set-Property $player 'ComponentInput' $input
$data=New-Blank 'Game.PlayerData';Set-Property $data 'ComponentPlayer' $player
$widget=New-Blank 'Game.GameWidget';Set-Property $widget 'PlayerData' $data
$view=New-Blank 'Game.ViewWidget';Set-Property $view 'GameWidget' $widget;Set-Property $widget 'ViewWidget' $view
$camera=[Activator]::CreateInstance($game.GetType('Game.FppCamera'),@($widget));Set-Field $widget 'm_activeCamera' $camera
$setup=$game.GetType('Game.BasePerspectiveCamera').GetMethod('SetupPerspectiveCamera',$flags)
$projection=$game.GetType('Game.BasePerspectiveCamera').GetMethod('CalculateBaseProjectionMatrix',$flags)
$fov=@();foreach($angle in @([single]0.5,[single]1,[single]1.5)){foreach($size in @(@(1180,720),@(1920,1080),@(720,1280),@(2560,720),@(720,720))){
 $game.GetType('Game.SettingsManager').GetProperty('ViewAngle').SetValue($null,$angle);Set-Field $view 'm_actualSize' (Vec2 $size[0] $size[1])
 Set-Property $camera 'Eye' $null;$m=$projection.Invoke($camera,@());$fov+=,[ordered]@{viewport=$size;view_angle=$angle;matrix=@($m.M11,$m.M22,$m.M33,$m.M34,$m.M43)}
}}
$rays=@();$matrixType=$engine.GetType('Engine.Matrix');$identity=$matrixType.GetField('Identity',$sf).GetValue($null)
foreach($pose in @(@(0.5,66.54875,0.5,0,0),@(12000.5,150,-5000.5,0.7,-0.2),@(-10.5,70.2,9.7,-2.2,0.3),@(0,65,0,0.2,1.55))){foreach($size in @(@(1180,720),@(1920,1080),@(720,1280),@(2560,720),@(720,720))){
 $game.GetType('Game.SettingsManager').GetProperty('ViewAngle').SetValue($null,[single]1);Set-Field $view 'm_actualSize' (Vec2 $size[0] $size[1]);Set-Property $camera 'Eye' $null;Set-Field $camera 'm_viewMatrix' $null
 $rotation=$matrixType.GetMethod('CreateFromYawPitchRoll').Invoke($null,@([single]$pose[3],[single]$pose[4],[single]0));$position=Vec3 $pose[0] $pose[1] $pose[2]
 $setup.Invoke($camera,@($position,$rotation.Forward,$rotation.Up))|Out-Null;$desktop=$camera.ViewMatrix;$proj=$projection.Invoke($camera,@())
 Set-Property $camera 'Eye' ([Enum]::ToObject($game.GetType('Game.VrEye'),0));Set-Field $camera 'm_viewMatrix' $desktop;Set-Field $camera 'm_screenProjectionMatrix' $proj;Set-Field $camera 'm_viewportSize' (Vec2 $size[0] $size[1])
 foreach($point in @(@(($size[0]/2),($size[1]/2)),@(0,0),@(($size[0]-1),($size[1]-1)),@(($size[0]/4),($size[1]*3/4)),@(($size[0]*0.9),($size[1]*0.2)))){
  $world=$camera.ScreenToWorld((Vec3 $point[0] $point[1] 1),$identity);$delta=Vec3 ($world.X-$position.X) ($world.Y-$position.Y) ($world.Z-$position.Z);$unit=$v3.GetMethod('Normalize').Invoke($null,@($delta))
  if(![single]::IsFinite($world.X)-or![single]::IsFinite($world.Y)-or![single]::IsFinite($world.Z)){throw 'Invalid ray context'}
  $rays+=,[ordered]@{eye=@($position.X,$position.Y,$position.Z);forward=@($rotation.Forward.X,$rotation.Forward.Y,$rotation.Forward.Z);up=@($rotation.Up.X,$rotation.Up.Y,$rotation.Up.Z);viewport=$size;point=@([single]$point[0],[single]$point[1]);direction=@($unit.X,$unit.Y,$unit.Z)}
 }
}}
Set-Property $camera 'Eye' $null;Set-Field $camera 'm_viewMatrix' $null
$game.GetType('Game.SettingsManager').GetProperty('ViewAngle').SetValue($null,[single]1)
Set-Field $view 'm_actualSize' (Vec2 1180 720);$m=$projection.Invoke($camera,@())
$setup.Invoke($camera,@((Vec3 0.5 66.54875 0.5),(Vec3 0 0 -1),(Vec3 0 1 0)))|Out-Null
$desktopView=$camera.ViewMatrix
# Actual Camera.ScreenToWorld has a UWP Window.Size getter. Supply cached source
# desktop projection and viewport and set Eye solely to select the sized-viewport
# branch. No source method is patched; no VR/device/game-input proof is claimed.
Set-Property $camera 'Eye' ([Enum]::ToObject($game.GetType('Game.VrEye'),0))
Set-Field $camera 'm_viewMatrix' $desktopView;Set-Field $camera 'm_screenProjectionMatrix' $m;Set-Field $camera 'm_viewportSize' (Vec2 1180 720)
$drag=New-ObjectOf 'Game.CanvasWidget';$measure=$game.GetType('Game.Widget').GetMethod('Measure',$flags);$arrange=$game.GetType('Game.Widget').GetMethod('Arrange',$flags)
$cases=@();foreach($kind in @('bag','creative','table','furnace','chest','clothing')){foreach($single in @($false,$true)){foreach($split in @($false,$true)){
 $inv=Inventory $kind;$slot=switch($kind){'table'{4}'furnace'{3}'clothing'{1}default{0}}
 $input.SetSplitSourceInventoryAndSlot($(if($split){$inv}else{$null}),$(if($split){$slot}else{-1}))
 $rows=@();foreach($point in @(@(590,360),@(24,24),@(1155,696))){
  $drag.Size=Vec2 100 100;$measure.Invoke($drag,@((Vec2 100 100)))|Out-Null;$arrange.Invoke($drag,@((Vec2 ($point[0]-50) ($point[1]-50)),(Vec2 100 100)))|Out-Null
  $payload=New-ObjectOf 'Game.InventoryDragData';$payload.Inventory=$inv;$payload.SlotIndex=$slot;$payload.DragMode=[Enum]::Parse($game.GetType('Game.DragMode'),$(if($single){'SingleItem'}else{'AllItems'}))
  $before=Snapshot $inv;(Read-Field $picks 'm_pickables').Clear();$world=$camera.ScreenToWorld((Vec3 $point[0] $point[1] 1),$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null));$eye=$camera.ViewPosition
  if(![single]::IsFinite($world.X)-or![single]::IsFinite($world.Y)-or![single]::IsFinite($world.Z)-or$world.Z-ge$eye.Z){throw 'Invalid source camera probe context'}
  $view.DragDrop($drag,$payload);$drops=@($picks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=@($_.Position.X,$_.Position.Y,$_.Position.Z);velocity=@($_.Velocity.X,$_.Velocity.Y,$_.Velocity.Z);creation=$_.CreationTime}})
  $rows+=,[ordered]@{point=$point;delta=@(($world.X-$eye.X),($world.Y-$eye.Y),($world.Z-$eye.Z));before=$before;after=(Snapshot $inv);drops=$drops}
 };$cases+=,[ordered]@{kind=$kind;slot=$slot;single=$single;split=$split;frames=$rows}
}}}
$doc=[ordered]@{format='WORLDDROP24/1';assemblies=$hashes;scope='Actual unmodified ViewWidget.DragDrop, inventory RemoveSlotItems, Camera.ScreenToWorld/Viewport.Unproject and normal source CalculateBaseProjectionMatrix. Cached desktop camera projection/viewport with Eye flag bypasses UWP Window.Size only; no VR, full running game or physical input claim.';projection=$fov;rays=$rays;cases=$cases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 35 -Compress));$manifest=[ordered]@{format='WORLDDROP24/1';sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;projection=$fov.Count;rays=$rays.Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json $manifest));Write-Host (ConvertTo-Json $manifest -Compress)
