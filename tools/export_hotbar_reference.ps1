[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/hotbar24'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
# Source widget constructors read the original fonts and atlas; an isolated real WARP device suffices.
$dx=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.dll'));$dx11=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.Direct3D11.dll'))
$driver=$dx.GetType('SharpDX.Direct3D.DriverType');if(!$driver){$driver=$dx11.GetType('SharpDX.Direct3D.DriverType')}
$native=$dx11.GetType('SharpDX.Direct3D11.Device').GetConstructor([type[]]@($driver)).Invoke(@([Enum]::Parse($driver,'Warp')))
$query=$native.GetType().GetMethods()|Where-Object{$_.Name-eq'QueryInterface'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq0}|Select-Object -First 1
$device=$query.MakeGenericMethod($dx11.GetType('SharpDX.Direct3D11.Device2')).Invoke($native,@());$wrapper=$engine.GetType('Engine.Graphics.Wrapper');$wrapper.GetField('Device',$sf).SetValue($null,$device);$wrapper.GetField('Context',$sf).SetValue($null,$device.ImmediateContext2)
$cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$fontMap=@{}
foreach($size in 12,24,32){$stream=[IO.File]::OpenRead((Join-Path $root "assets/imported/Fonts/Pericles$size.bin"));try{$font=$engine.GetType('Engine.Content.BitmapFontContentReader').GetMethod('ReadBitmapFont').Invoke($null,@($stream))}finally{$stream.Dispose()};$cache.Invoke($null,@("Fonts/Pericles$size",$font))|Out-Null;$fontMap[$size]=$font}
$engine.GetType('Engine.Media.BitmapFont').GetField('m_debugFont',$sf).SetValue($null,$fontMap[24])
$stream=[IO.File]::OpenRead((Join-Path $root 'assets/imported/Atlases/AtlasTexture.png'));try{$image=$engine.GetType('Engine.Media.Image').GetMethod('Load',[type[]]@([IO.Stream])).Invoke($null,@($stream))}finally{$stream.Dispose()}
$atlas=$engine.GetType('Engine.Graphics.Texture2D').GetMethod('Load',[type[]]@($engine.GetType('Engine.Media.Image'),[int])).Invoke($null,@($image,1))
$game.GetType('Game.TextureAtlasManager').GetMethod('LoadTextureAtlas',$sf).Invoke($null,@($atlas,[IO.File]::ReadAllText((Join-Path $root 'assets/imported/Atlases/Atlas.txt')),'Textures/Atlas/'))|Out-Null
$xml=[System.Xml.Linq.XElement]::Parse([IO.File]::ReadAllText((Join-Path $root 'assets/imported/Widgets/ShortInventoryWidget.xml')));$cache.Invoke($null,@('Widgets/ShortInventoryWidget',$xml))|Out-Null
$vd=$entities.GetType('TemplatesDatabase.ValuesDictionary');$entityType=$entities.GetType('GameEntitySystem.Entity');$projectType=$entities.GetType('GameEntitySystem.Project')
function Setup-Inventory([bool]$creative,[bool]$hasFrame){
 $script:project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($projectType);$subs=[Activator]::CreateInstance($projectType.GetField('m_subsystems',$flags).FieldType)
 $script:picks=New-ObjectOf 'Game.SubsystemPickables';$info=New-Blank 'Game.SubsystemGameInfo';Set-Property $info 'TotalElapsedGameTime' ([double]123.5);Set-Field $picks 'm_subsystemGameInfo' $info
 $terrain=New-ObjectOf 'Game.Terrain';$null=$terrain.AllocateChunk(0,0);$sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 foreach($s in @($picks,$sub)){$subs.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $subs
 $script:entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entityType);Set-Field $entity 'm_project' $project;$components=[Activator]::CreateInstance($entityType.GetField('m_components',$flags).FieldType);Set-Field $entity 'm_components' $components
 if($hasFrame){$frame=New-ObjectOf 'Game.ComponentFrame';Set-Field $frame 'm_entity' $entity;$frame.Position=Vec3 1.5 65 .5;$axis=Vec3 0 1 0;$rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@($axis,[single]0.7));$frame.Rotation=$rotation;$components.Add($frame)}
 $script:inv=New-ObjectOf $(if($creative){'Game.ComponentCreativeInventory'}else{'Game.ComponentInventory'});Set-Field $inv 'm_entity' $entity;$components.Add($inv)
 if($creative){$values=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('MalePlayer',$true))['CreativeInventory']}
 else{$values=[Activator]::CreateInstance($vd);$values.SetValue('SlotsCount',[int]26);$values.SetValue('Slots',[Activator]::CreateInstance($vd));$values.SetValue('ActiveSlotIndex',[int]0)}
 $inv.GetType().GetMethod('Load',$flags).Invoke($inv,@($values,$null))|Out-Null
}
function State {
 $slots=@();$capacity=@();foreach($i in 0..25){$slots+=,@($inv.GetSlotValue($i),$inv.GetSlotCount($i));$capacity+=,[int]$inv.GetSlotCapacity($i,9)}
 $drops=@();foreach($d in (Read-Field $picks 'm_pickables')){$drops+=,[ordered]@{value=$d.Value;count=$d.Count;position=@($d.Position.X,$d.Position.Y,$d.Position.Z);velocity=@($d.Velocity.X,$d.Velocity.Y,$d.Velocity.Z);creation=$d.CreationTime}}
 return [ordered]@{visible=$inv.VisibleSlotsCount;active=$inv.ActiveSlotIndex;slots=$slots;capacity=$capacity;drops=$drops}
}
$traces=@();foreach($creative in @($false,$true)){foreach($frame in @($false,$true)){
 Setup-Inventory $creative $frame;$inv.AddSlotItems(7,9,5);$inv.AddSlotItems(8,(3-bor(1-shl14)),2);$inv.AddSlotItems(9,29,1);$inv.ActiveSlotIndex=9
 $frames=@();foreach($value in @(-4,0,1,3,7,7,10,10,9,8,7,12,6,10)){
  $inv.VisibleSlotsCount=[int]$value;$frames+=,[ordered]@{op=@('visible',$value);state=(State)}
  foreach($active in @(-1,0,6,7,9,100)){$inv.ActiveSlotIndex=[int]$active;$frames+=,[ordered]@{op=@('active',$active);state=(State)}}
 }
 $traces+=,[ordered]@{creative=$creative;frame=$frame;position=@(1.5,65,.5);yaw=[single]0.7;frames=$frames}
}}
$measure=@();foreach($creative in @($false,$true)){
 Setup-Inventory $creative $false;$widget=New-ObjectOf 'Game.ShortInventoryWidget';$widget.AssignComponents($inv)
 foreach($width in @(-1,0,320,848.9999,849,920.9999,921,992.9999,993,1064.9999,1065,1180,2000)){
  $widget.MeasureOverride((Vec2 $width 200));$widget.ArrangeOverride();$grid=Read-Field $widget 'm_inventoryGrid';$cells=@();foreach($cell in $grid.Children){$cells+=,[ordered]@{index=(Read-Field $cell 'm_slotIndex');size=@($cell.Size.X,$cell.Size.Y);bevel=@($cell.BevelColor.R,$cell.BevelColor.G,$cell.BevelColor.B,$cell.BevelColor.A);center=@($cell.CenterColor.R,$cell.CenterColor.G,$cell.CenterColor.B,$cell.CenterColor.A)}}
  $measure+=,[ordered]@{creative=$creative;width=[single]$width;visible=$inv.VisibleSlotsCount;columns=$grid.ColumnsCount;rows=$grid.RowsCount;cells=$cells}
 }
}
$display=$engine.GetType('Engine.Graphics.Display');$target=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.RenderTarget2D'),@(32,32,1,[Enum]::Parse($engine.GetType('Engine.Graphics.ColorFormat'),'Rgba8888'),[Enum]::Parse($engine.GetType('Engine.Graphics.DepthFormat'),'Depth24Stencil8')));$display.GetProperty('RenderTarget').SetValue($null,$target)
$screen=$game.GetType('Game.ScreensManager');$rootWidget=New-ObjectOf 'Game.CanvasWidget';$screen.GetProperty('RootWidget').SetValue($null,$rootWidget);$layout=@()
foreach($scale in @(.5,.7,1.)){foreach($size in @(@(1180,720),@(1920,1080),@(960,540),@(720,1280),@(2560,720))){
 $game.GetType('Game.SettingsManager').GetProperty('UIScale').SetValue($null,[single]$scale);$display.GetProperty('Viewport').SetValue($null,[Activator]::CreateInstance($engine.GetType('Engine.Graphics.Viewport'),@([int]0,[int]0,[int]$size[0],[int]$size[1],[single]0,[single]1)))
 $screen.GetMethod('LayoutAndDrawWidgets',$sf).Invoke($null,@())|Out-Null;$m=$rootWidget.LayoutTransform;$layout+=,[ordered]@{viewport=$size;ui_scale=[single]$scale;actual=@($rootWidget.ActualSize.X,$rootWidget.ActualSize.Y);scale=@($m.M11,$m.M22)}
}}
$shape=New-ObjectOf 'Game.BevelledRectangleWidget';$shape.Size=Vec2 72 72;$shape.BevelSize=[single]-2;$shape.DirectionalLight=[single]0.15;$colorType=$engine.GetType('Engine.Color');$color=[Activator]::CreateInstance($colorType,@(181,172,154));$multiply=$colorType.GetMethod('op_Multiply',$sf,$null,[type[]]@($colorType,[single]),$null);$shape.BevelColor=$multiply.Invoke($null,@($color,[single]0.6));$shape.CenterColor=$multiply.Invoke($null,@($color,[single]0.33));$game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($shape,@((Vec2 72 72)))|Out-Null;$game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($shape,@((Vec2 0 0),(Vec2 72 72)))|Out-Null;$context=New-ObjectOf 'Game.Widget+DrawContext';$shape.Draw($context);$batch=Read-Field $shape 'm_flatBatch';$vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
if($vertices.Count-eq0){throw 'Source short-slot draw unexpectedly empty'}
$skin=[ordered]@{name='short-slot';size=@(72,72);vertices=$vertices;indices=@($batch.TriangleIndices)}
$document=[ordered]@{format='HOTBAR24/1';assemblies=$hashes;scope='Actual unmodified inventory/creative visibility and active setters, fixed-velocity DropSlotItems/AddPickable, actual ShortInventoryWidget constructor/MeasureOverride, actual ScreensManager.LayoutAndDrawWidgets on an empty root and original bevel Draw. Real isolated D3D11 WARP fonts/atlas, no method patches; not a complete source game framebuffer.';traces=$traces;measure=$measure;layout=$layout;skin=$skin}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $document -Depth 30 -Compress));$manifest=[ordered]@{format='HOTBAR24/1';traces=$traces.Count;setter_frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;measure=$measure.Count;layout=$layout.Count;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));Write-Host (ConvertTo-Json $manifest -Compress)
$target.Dispose();$device.Dispose();$native.Dispose()
