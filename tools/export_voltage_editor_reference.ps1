[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/voltage-editor-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
$veSlotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$veDialogType=$game.GetType('Game.DialogsManager');$veClock=$engine.GetType('Engine.Time')
$veRoot=New-ObjectOf 'Game.CanvasWidget';$veRoot.Size=Vec2 500 300;$veRoot.WidgetsHierarchyInput=$sleepInput;Set-Property $sleepWidget 'GuiWidget' $veRoot
$engine.GetType('Engine.Dispatcher').GetMethod('Initialize').Invoke($null,@())|Out-Null
function VBag([bool]$creative,[int]$value,[int]$count){
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $exSub.Project
 Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
 $bag=New-ObjectOf $(if($creative){'Game.ComponentCreativeInventory'}else{'Game.ComponentInventory'});Set-Field $bag 'm_entity' $entity;(Read-Field $entity 'm_components').Add($bag)
 $slots=Read-Field $bag 'm_slots';foreach($i in 0..25){if($creative){$slots.Add(0)}else{$slots.Add([Activator]::CreateInstance($veSlotType))}}
 if($creative){Set-Property $bag 'OpenSlotsCount' ([int]26)};$bag.VisibleSlotsCount=7;$bag.AddSlotItems(0,$value,$count);return $bag
}
function VDialog {
 $all=$veDialogType.GetProperty('Dialogs',$sf).GetValue($null)
 if($all.Count-ne1){throw "Expected one actual original voltage dialog, got $($all.Count)"}
 $d=$all[0];if($d.GetType().FullName-ne'Game.EditVoltageLevelDialog'){throw 'Unexpected original dialog'}
 return $d
}
function VClose($d,[bool]$cancel){
 $click=Read-Field (Read-Field $d 'm_okButton') 'm_clickableWidget'
 if($cancel){Set-Property $sleepInput 'Cancel' $true}else{Set-Property $click 'IsClicked' $true}
 $d.Update();Set-Property $click 'IsClicked' $false;Set-Property $sleepInput 'Cancel' $false
 if($veDialogType.GetProperty('Dialogs',$sf).GetValue($null).Count-ne0){throw 'Original dialog did not dismiss'}
 $veClock.GetProperty('FrameDuration',$sf).SetValue($null,[single]1);$veDialogType.GetMethod('Update',$sf).Invoke($null,@())|Out-Null
}
$veNames=@(@(138,'SubsystemBatteryBlockBehavior'),@(141,'SubsystemSwitchBlockBehavior'),@(142,'SubsystemButtonBlockBehavior'))
$veItems=@();$veWorld=@();$veLevels=@();$veQuantization=@();$veLayout=@();$veEditable=@();$veDrags=@()
foreach($i in 0..1023){if($blocks[$i].IsEditable){$veEditable+=$i}}
foreach($entry in $veNames){foreach($creative in @($false,$true)){foreach($count in @(1,8)){foreach($data in @(0,7,255,2047)){foreach($level in @(0,7,8,15)){foreach($cancel in @($false,$true)){
 $id=[int]$entry[0];$value=[int]($id-bor($data-shl14));$bag=VBag $creative $value $count
 $behavior=New-ObjectOf ('Game.'+$entry[1]);Set-Property $behavior 'SubsystemTerrain' $exSub;Set-Field $behavior 'm_project' $exSub.Project
 $before=@($bag.GetSlotValue(0),$bag.GetSlotCount(0))
 if(!$behavior.OnEditInventoryItem($bag,0,$clothingPlayer)){throw 'Original edit inventory handler rejected'}
 $d=VDialog;$slider=Read-Field $d 'm_voltageSlider';$initial=[int](Read-Field $d 'm_voltageLevel')
 $slider.Value=[single]$level;Set-Property $slider 'IsSliding' $true;$d.Update();Set-Property $slider 'IsSliding' $false
 $label=$slider.Text;VClose $d $cancel
 $veItems+=,[ordered]@{id=$id;creative=$creative;count=$count;data=$data;level=$level;cancel=$cancel;before=$before;initial_level=$initial;label=$label;after=@($bag.GetSlotValue(0),$bag.GetSlotCount(0))}
}}}}}}

. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Wire','Battery','Lightbulbs','Switch','Button')
foreach($id in @(133,138,139,141,142)){$blocks[$id].Initialize()}
foreach($entry in $veNames){foreach($level in @(7,8,15)){foreach($cancel in @($false,$true)){
 foreach($chunk in @($exTerrain.AllocatedChunks)){$exTerrain.FreeChunk($chunk)}
 foreach($x in @(-1,0,1)){foreach($z in @(-1,0,1)){$chunk=$exTerrain.AllocateChunk([int]$x,[int]$z);$chunk.AreBehaviorsNotified=$true;$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
 $c=New-ObjectOf 'Game.SubsystemElectricity';Set-Property $c 'SubsystemTerrain' $exSub;Set-Property $c 'SubsystemTime' $clothingClock;Set-Property $c 'SubsystemAudio' $exAudio;Set-Field $c 'm_project' $exSub.Project
 $subs=Read-Field $exSub.Project 'm_subsystems';foreach($old in @($subs|Where-Object{$_.GetType()-eq$c.GetType()})){$subs.Remove($old)|Out-Null};$subs.Add($c)
 $id=[int]$entry[0];$data=if($id-eq138){0}elseif($id-eq141){9}else{4};$initial=[int]($id-bor($data-shl14));$wire=[int](133-bor(16-shl14))
 foreach($x in 0..3){$exTerrain.SetCellValueFast($x,64,0,3);$v=if($x-eq0){$initial}elseif($x-eq3){139-bor(4-shl14)}else{$wire};$exTerrain.SetCellValueFast($x,65,0,[int]$v);$c.OnElectricElementBlockGenerated($x,65,0)}
 foreach($frame in 0..9){$old=$exTerrain.GetCellValue(3,65,0);$c.Update([single](1./30.));if($exTerrain.GetCellValue(3,65,0)-ne$old){$c.OnElectricElementBlockModified(3,65,0)}}
 if($id-eq142){$c.GetElectricElement(0,65,0,4).Press();$old=$exTerrain.GetCellValue(3,65,0);$c.Update([single](1./30.));if($exTerrain.GetCellValue(3,65,0)-ne$old){$c.OnElectricElementBlockModified(3,65,0)}}
 $before=@(0..3|ForEach-Object{$exTerrain.GetCellValue($_,65,0)});$step=$c.CircuitStep
 $behavior=New-ObjectOf ('Game.'+$entry[1]);Set-Property $behavior 'SubsystemTerrain' $exSub;Set-Field $behavior 'm_project' $exSub.Project
 if(!$behavior.OnEditBlock(0,65,0,[int]$before[0],$clothingPlayer)){throw 'Original world handler rejected'}
 $d=VDialog;$slider=Read-Field $d 'm_voltageSlider';$slider.Value=[single]$level;Set-Property $slider 'IsSliding' $true;$d.Update();Set-Property $slider 'IsSliding' $false;VClose $d $cancel
 $edited=$exTerrain.GetCellValue(0,65,0);if($edited-ne$before[0]){$c.OnElectricElementBlockModified(0,65,0)}
 $frames=@()
 foreach($frame in 0..29){
  $old=$exTerrain.GetCellValue(3,65,0);$c.Update([single](1./30.));if($exTerrain.GetCellValue(3,65,0)-ne$old){$c.OnElectricElementBlockModified(3,65,0)}
  $nodes=@((Read-Field $c 'm_electricElements').Keys);$views=@()
  foreach($node in $nodes){$locations=@();foreach($cf in $node.CellFaces){$locations+=,@($cf.X,$cf.Y,$cf.Z,$cf.Face)};$views+=,[ordered]@{cells=$locations;output=$node.GetOutputVoltage(0);connections=$node.Connections.Count}}
  $frames+=,[ordered]@{frame=$frame;step=$c.CircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int]$c.GetType().GetField('SimulatedElectricElements',$sf).GetValue($null);values=@(0..3|ForEach-Object{$exTerrain.GetCellValue($_,65,0)});nodes=$views}
 }
 $veWorld+=,[ordered]@{id=$id;level=$level;cancel=$cancel;initial=$initial;before=$before;before_step=$step;edited=$edited;dt=[single](1./30.);frames=$frames}
}}}

$veType=$game.GetType('Game.EditVoltageLevelDialog')
foreach($level in 0..15){
 $d=[Activator]::CreateInstance($veType,@([int]$level,$null));$slider=Read-Field $d 'm_voltageSlider'
 $veLevels+=,[ordered]@{level=$level;slider=$slider.Value;text=$slider.Text}
 if($level-eq0){
  $veRoot.Children.Add($d);$widgetType=$game.GetType('Game.Widget')
  $widgetType.GetMethod('Measure',$flags).Invoke($veRoot,@((Vec2 500 300)))|Out-Null;$widgetType.GetMethod('Arrange',$flags).Invoke($veRoot,@((Vec2 0 0),(Vec2 500 300)))|Out-Null
  foreach($w in @($slider,(Read-Field $slider 'm_canvasWidget'),(Read-Field $slider 'm_tabWidget'),(Read-Field $slider 'm_labelWidget'),(Read-Field $d 'm_okButton'),(Read-Field $d 'm_cancelButton'))){$p=$w.GlobalTransform.Translation;$veLayout+=,[ordered]@{type=$w.GetType().Name;name=$w.Name;position=@($p.X,$p.Y);size=@($w.ActualSize.X,$w.ActualSize.Y)}}
  $veRoot.Children.Remove($d)|Out-Null
 }
 foreach($requested in @(-3,-0.1,0,0.49,0.5,0.51,1.5,2.5,7.5,8.5,14.5,15,18)){
  $slider.Value=[single]$requested;$veQuantization+=,[ordered]@{initial=$level;requested=[single]$requested;actual=$slider.Value}
 }
}
foreach($case in @(@{name='thumb-drag';initial=7;points=@(@(150,28),@(305,28),@(15,28),$null)},@{name='track-ignored';initial=7;points=@(@(45,28),@(305,28),$null)},@{name='clamp-outside';initial=7;points=@(@(150,28),@(400,28),@(-50,28),$null)})){
 $d=[Activator]::CreateInstance($veType,@([int]$case.initial,$null));$slider=Read-Field $d 'm_voltageSlider';$veRoot.Children.Add($d)
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($veRoot,@((Vec2 500 300)))|Out-Null;$game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($veRoot,@((Vec2 0 0),(Vec2 500 300)))|Out-Null
 $frames=@();$i=0
 foreach($p in $case.points){
  $sleepInput.Clear();if($null-ne$p){$screen=$slider.WidgetToScreen((Vec2 $p[0] $p[1]));Set-Property $sleepInput 'Press' $screen;if($i-eq0){Set-Property $sleepInput 'Tap' $screen}}
  $slider.Update();$d.Update();$frames+=,[ordered]@{value=$slider.Value;level=(Read-Field $d 'm_voltageLevel');text=$slider.Text;sliding=$slider.IsSliding;completed=$slider.SlidingCompleted};$i++
 }
 $veRoot.Children.Remove($d)|Out-Null;$veDrags+=,[ordered]@{name=$case.name;initial=$case.initial;points=$case.points;frames=$frames}
}
$assets=[ordered]@{}
foreach($name in @('Dialogs/EditVoltageLevelDialog.xml','Widgets/SliderContents.xml','Styles/DialogArea.xml','Styles/ButtonStyle_160x60.xml')){
 $path=Join-Path $root "assets/imported/$name";if(Test-Path $path){$assets[$name]=(Get-FileHash $path).Hash.ToLowerInvariant()}
}
$doc=[ordered]@{format='VOLTAGE-EDITOR24/1';assemblies=$hashes;assets=$assets;scope='Unmodified original inventory/world OnEdit callbacks, dialog constructor/Update/OK/Cancel, real inventories and full circuit continuation; original slider setters/normalized press-drag-release and layout. Real offscreen WARP fonts/atlas. Declared scene and next-frame terrain notifications; not original hardware input or framebuffer.';items=$veItems;world=$veWorld;levels=$veLevels;quantization=$veQuantization;layout=$veLayout;editable_ids=$veEditable;drags=$veDrags}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();items=$veItems.Count;world_courses=$veWorld.Count;world_frames=540;levels=$veLevels.Count;quantization=$veQuantization.Count;editable_ids=$veEditable.Count;drag_courses=$veDrags.Count;drag_frames=11}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 8));$manifest|ConvertTo-Json
$device2.Dispose();$native.Dispose()
