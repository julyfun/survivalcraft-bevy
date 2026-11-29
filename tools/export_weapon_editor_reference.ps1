[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/weapon-editor-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$sourceWidgetType=$game.GetType('Game.Widget');$measure=$sourceWidgetType.GetMethod('Measure',$flags);$arrange=$sourceWidgetType.GetMethod('Arrange',$flags)
function New-Bag([bool]$creative,[int]$value){
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $exSub.Project
 Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
 $bag=New-ObjectOf $(if($creative){'Game.ComponentCreativeInventory'}else{'Game.ComponentInventory'});Set-Field $bag 'm_entity' $entity;(Read-Field $entity 'm_components').Add($bag)
 $slots=Read-Field $bag 'm_slots';foreach($i in 0..25){if($creative){$slots.Add(0)}else{$slots.Add([Activator]::CreateInstance($slotType))}}
 if($creative){Set-Property $bag 'OpenSlotsCount' ([int]26)};$bag.VisibleSlotsCount=7;$bag.AddSlotItems(1,$value,1);return $bag
}
function New-Editor([string]$name,$bag,[int]$index=1){
 $rootWidget=New-ObjectOf 'Game.CanvasWidget';$rootWidget.Size=Vec2 614 382
 $input=[Activator]::CreateInstance($game.GetType('Game.WidgetInput'),@([Enum]::ToObject($game.GetType('Game.WidgetInputDevice'),0)));$rootWidget.WidgetsHierarchyInput=$input
 $panel=[Activator]::CreateInstance($game.GetType("Game.${name}Widget"),@($bag,$index));$rootWidget.Children.Add($panel)
 $measure.Invoke($rootWidget,@((Vec2 614 382)))|Out-Null;$arrange.Invoke($rootWidget,@((Vec2 0 0),(Vec2 614 382)))|Out-Null
 return [pscustomobject]@{root=$rootWidget;panel=$panel;input=$input;slot=(Read-Field $panel 'm_inventorySlotWidget')}
}
function Snapshot($editor,$bag,[string]$op){
 $value=$bag.GetSlotValue(1);return [ordered]@{op=$op;value=$value;count=$bag.GetSlotCount(1);draw=(($value-shr14)-band15);drag_offset=(Read-Field $editor.panel 'm_dragStartOffset');instruction=(Read-Field $editor.panel 'm_instructionsLabel').Text}
}
$layouts=@();$instructions=@();$backgrounds=@();$slotShape=$null
foreach($entry in @(@('Bow',191),@('Crossbow',200),@('Musket',212))){
 $name=$entry[0];$bag=New-Bag $false $entry[1];$editor=New-Editor $name $bag;$rows=@()
 foreach($widget in @($editor.slot,(Read-Field $editor.panel 'm_inventoryGrid'),(Read-Field $editor.panel 'm_instructionsLabel'),(Read-Field $editor.slot 'm_blockIconWidget'),(Read-Field $editor.slot 'm_healthBarWidget'))){$p=$widget.GlobalTransform.Translation;$rows+=,[ordered]@{type=$widget.GetType().Name;name=$widget.Name;position=@($p.X,$p.Y);size=@($widget.ActualSize.X,$widget.ActualSize.Y)}}
 $grid=Read-Field $editor.panel 'm_inventoryGrid';$slots=@();foreach($s in $grid.Children){$p=$s.GlobalTransform.Translation;$slots+=,[ordered]@{index=(Read-Field $s 'm_slotIndex');position=@($p.X,$p.Y);size=@($s.ActualSize.X,$s.ActualSize.Y)}}
 $layouts+=,[ordered]@{name=$name;xml_sha256=(Get-FileHash (Join-Path $root "assets/imported/Widgets/${name}Widget.xml")).Hash.ToLowerInvariant();widgets=$rows;slots=$slots;processing_only=$editor.slot.ProcessingOnly;hide_highlight=$editor.slot.HideHighlightRectangle;hide_edit=$editor.slot.HideEditOverlay;view=@($editor.slot.CustomViewMatrix.ToString())}
 $node=([System.Xml.Linq.XElement]::Load((Join-Path $root "assets/imported/Widgets/${name}Widget.xml"))).Elements()|Where-Object{$_.Name.LocalName-eq'BevelledRectangleWidget'}|Select-Object -First 1
 $background=New-ObjectOf 'Game.BevelledRectangleWidget';$background.LoadContents($null,$node);$measure.Invoke($background,@((Vec2 614 382)))|Out-Null;$arrange.Invoke($background,@((Vec2 0 0),(Vec2 614 382)))|Out-Null
 $dc=New-ObjectOf 'Game.Widget+DrawContext';$background.Draw($dc);$batch=Read-Field $background 'm_flatBatch';$v=@($batch.TriangleVertices|ForEach-Object{,@($_.Position.X,$_.Position.Y,[int]$_.Color.R,[int]$_.Color.G,[int]$_.Color.B,[int]$_.Color.A)})
 $backgrounds+=,[ordered]@{name=$name;size=@(614,382);vertices=$v;indices=@($batch.TriangleIndices)}
 foreach($data in @(0,1,2,3,4,15,16,31,127,255,65280,65535)){
  $bag.RemoveSlotItems(1,9999)|Out-Null;$value=$entry[1]-bor($data-shl14);$bag.AddSlotItems(1,$value,1);$editor.panel.Update();$instructions+=,[ordered]@{name=$name;value=$value;text=(Read-Field $editor.panel 'm_instructionsLabel').Text}
 }
 if(!$slotShape){$bevel=Read-Field $editor.slot 'm_rectangleWidget';$dc=New-ObjectOf 'Game.Widget+DrawContext';$bevel.Draw($dc);$batch=Read-Field $bevel 'm_flatBatch';$v=@($batch.TriangleVertices|ForEach-Object{,@(( $_.Position.X-36),($_.Position.Y-52),[int]$_.Color.R,[int]$_.Color.G,[int]$_.Color.B,[int]$_.Color.A)});$slotShape=[ordered]@{name='weapon-editor-slot';size=@(230,288);vertices=$v;indices=@($batch.TriangleIndices)}}
 $editor.root.Children.Clear()
}
$bars=@();$bag=New-Bag $false 200;$editor=New-Editor 'Crossbow' $bag;$bar=Read-Field $editor.slot 'm_healthBarWidget'
foreach($i in 0..24){$bar.Value=[single]([single]$i/[single]24);$dc=New-ObjectOf 'Game.Widget+DrawContext';$bar.Draw($dc);$vertices=@();foreach($batch in $dc.PrimitivesRenderer2D.TexturedBatches){foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.TexCoord.X,$v.TexCoord.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}};$bars+=,[ordered]@{value=$bar.Value;vertices=$vertices}}
$editor.root.Children.Clear()
$type=$game.GetType('Game.CrossbowWidget');$toPosition=$type.GetMethod('DrawToPosition',$sf);$toDraw=$type.GetMethod('PositionToDraw',$sf)
$positions=@();foreach($draw in 0..15){$positions+=,[ordered]@{draw=$draw;position=$toPosition.Invoke($null,@([int]$draw))}}
$rounds=@();foreach($i in -4..34){foreach($delta in @(-.00002,0,.00002)){[single]$p=[single]([single]85+[single]([single]5.4*[single]([single]$i/[single]2)))+[single]$delta;$rounds+=,[ordered]@{position=$p;draw=$toDraw.Invoke($null,@($p))}}}
$traces=@()
foreach($creative in @($false,$true)){
 foreach($case in @(@{name='partial-release';data=0;points=@(@(115,85),@(115,139),$null)},@{name='full-release';data=0;points=@(@(115,85),@(115,166),$null)},@{name='outside-x';data=0;points=@(@(140,85),@(115,166),$null)},@{name='outside-y';data=0;points=@(@(115,110),@(115,166),$null)},@{name='offset';data=0;points=@(@(115,100),@(115,181),$null)},@{name='ready-blocked';data=111;points=@(@(115,166),@(115,85),$null)},@{name='loaded-partial';data=96;points=@(@(115,85),@(115,166),$null)})){
  $bag=New-Bag $creative (200-bor(($case.data-bor(19-shl8))-shl14));$editor=New-Editor 'Crossbow' $bag;$frames=@((Snapshot $editor $bag 'initial'));$j=0
  foreach($point in $case.points){$editor.input.Clear();if($null-ne$point){$global=$editor.slot.WidgetToScreen((Vec2 $point[0] $point[1]));Set-Property $editor.input 'Press' $global;if($j-eq0){Set-Property $editor.input 'Tap' $global}};$editor.panel.Update();$frames+=,(Snapshot $editor $bag $(if($point){'press'}else{'release'}));$j++}
  $traces+=,[ordered]@{name=$case.name;creative=$creative;points=$case.points;frames=$frames};$editor.root.Children.Clear()
 }
}
# Execute full owned-inventory courses with the actual registered handlers.
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
foreach($i in 0..1023){$all[$i]=[Array]::CreateInstance($bt,0)}
foreach($pair in @(@(191,'SubsystemBowBlockBehavior'),@(200,'SubsystemCrossbowBlockBehavior'),@(212,'SubsystemMusketBlockBehavior'))){$behavior=New-ObjectOf ('Game.'+$pair[1]);Set-Field $behavior 'm_project' $exSub.Project;$a=[Array]::CreateInstance($bt,1);$a[0]=$behavior;$all[$pair[0]]=$a}
Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $behaviors 'm_project' $exSub.Project
$subs=Read-Field $exSub.Project 'm_subsystems';foreach($old in @($subs|Where-Object{$_.GetType()-eq$behaviors.GetType()})){$subs.Remove($old)|Out-Null};$subs.Add($behaviors)
$drop=$game.GetType('Game.InventorySlotWidget').GetMethod('HandleDragDrop',$flags)
function Course-Frame([string]$op,$editor,$bag){
 if($editor){$editor.panel.Update()};$slots=@();foreach($i in 0..25){$slots+=,@($bag.GetSlotValue($i),$bag.GetSlotCount($i))}
 return [ordered]@{op=$op;slots=$slots;instruction=$(if($editor){(Read-Field $editor.panel 'm_instructionsLabel').Text}else{$null})}
}
function Course-Press($editor,[single]$y,[switch]$Tap){$editor.input.Clear();$point=$editor.slot.WidgetToScreen((Vec2 115 $y));Set-Property $editor.input 'Press' $point;if($Tap){Set-Property $editor.input 'Tap' $point};$editor.panel.Update();Set-Property $editor.input 'Tap' $null}
function Course-Drop($editor,$bag,[int]$from,[int]$to){$drop.Invoke($editor.slot,@($bag,$from,[Enum]::Parse($game.GetType('Game.DragMode'),'AllItems'),$bag,$to))|Out-Null}
$courses=@()
foreach($creative in @($false,$true)){
 $bag=New-Bag $creative 200;$bag.RemoveSlotItems(1,9999)|Out-Null
 foreach($initial in @(@(0,192,5),@(1,(191-bor((37-shl8)-shl14)),1),@(2,(192-bor(5-shl14)),5),@(3,(200-bor((19-shl8)-shl14)),1),@(4,109,5),@(5,205,5),@(6,(212-bor((4-bor(23-shl8))-shl14)),1),@(10,(214-bor(1-shl14)),5))){$bag.AddSlotItems($initial[0],$initial[1],$initial[2])}
 $editor=New-Editor 'Crossbow' $bag 3;$frames=@((Course-Frame 'open-crossbow' $editor $bag))
 Course-Press $editor 85 -Tap;Course-Press $editor 139;$frames+=,(Course-Frame 'partial-pull' $editor $bag)
 $editor.input.Clear();$frames+=,(Course-Frame 'partial-release' $editor $bag)
 Course-Press $editor 85 -Tap;Course-Press $editor 166;$frames+=,(Course-Frame 'full-pull' $editor $bag)
 $editor.input.Clear();$frames+=,(Course-Frame 'full-release' $editor $bag)
 Course-Drop $editor $bag 2 3;$frames+=,(Course-Frame 'load-bolt' $editor $bag)
 Course-Press $editor 166 -Tap;Course-Press $editor 85;$editor.input.Clear();$frames+=,(Course-Frame 'ready-pull-blocked' $editor $bag)
 Course-Drop $editor $bag 4 3;$frames+=,(Course-Frame 'wrong-item-blocked' $editor $bag)
 $editor.root.Children.Clear();$frames+=,(Course-Frame 'close-select-bow' $null $bag)
 $editor=New-Editor 'Bow' $bag 1;$frames+=,(Course-Frame 'open-bow' $editor $bag)
 Course-Drop $editor $bag 0 1;$frames+=,(Course-Frame 'load-arrow' $editor $bag)
 $editor.root.Children.Clear();$frames+=,(Course-Frame 'close-select-musket' $null $bag)
 $editor=New-Editor 'Musket' $bag 6;$frames+=,(Course-Frame 'open-musket' $editor $bag)
 Course-Drop $editor $bag 4 6;$frames+=,(Course-Frame 'load-powder' $editor $bag)
 Course-Drop $editor $bag 5 6;$frames+=,(Course-Frame 'load-wad' $editor $bag)
 Course-Drop $editor $bag 10 6;$frames+=,(Course-Frame 'load-bullet' $editor $bag)
 $editor.root.Children.Clear();$frames+=,(Course-Frame 'close-final' $null $bag)
 $courses+=,[ordered]@{creative=$creative;frames=$frames}
}
$doc=[ordered]@{format='WEAPON-EDITOR24/1';assemblies=$hashes;scope='Actual original constructors, XML setters, Measure/Arrange, instruction Update, CrossbowWidget.Update and private conversion methods. Controlled IInventory and normalized WidgetInput; offscreen WARP loads fonts. No physical input, full game scheduler, aim or firing claim.';courses=$courses;layouts=$layouts;slot_shape=$slotShape;bars=$bars;backgrounds=$backgrounds;instructions=$instructions;positions=$positions;rounds=$rounds;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();layouts=$layouts.Count;instructions=$instructions.Count;positions=$positions.Count;rounds=$rounds.Count;bars=$bars.Count;traces=$traces.Count;course_frames=34;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
$device2.Dispose();$native.Dispose()
