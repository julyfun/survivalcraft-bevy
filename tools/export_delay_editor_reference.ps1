[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/delay-editor-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
$veSlotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$veDialogType=$game.GetType('Game.DialogsManager');$veClock=$engine.GetType('Engine.Time')
$veRoot=New-ObjectOf 'Game.CanvasWidget';$veRoot.Size=Vec2 600 360;$veRoot.WidgetsHierarchyInput=$sleepInput;Set-Property $sleepWidget 'GuiWidget' $veRoot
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
 $d=$all[0];if($d.GetType().FullName-ne'Game.EditAdjustableDelayGateDialog'){throw 'Unexpected original dialog'}
 return $d
}
function VClose($d,[bool]$cancel){
 $click=Read-Field (Read-Field $d 'm_okButton') 'm_clickableWidget'
 if($cancel){Set-Property $sleepInput 'Cancel' $true}else{Set-Property $click 'IsClicked' $true}
 $d.Update();Set-Property $click 'IsClicked' $false;Set-Property $sleepInput 'Cancel' $false
 if($veDialogType.GetProperty('Dialogs',$sf).GetValue($null).Count-ne0){throw 'Original dialog did not dismiss'}
 $veClock.GetProperty('FrameDuration',$sf).SetValue($null,[single]1);$veDialogType.GetMethod('Update',$sf).Invoke($null,@())|Out-Null
}

$deItems=@();$deLevels=@();$deSteps=@();$deQuant=@();$deLayout=@()
foreach($creative in @($false,$true)){foreach($count in @(1,8)){foreach($data in @(0,31,32,255,2047,8191)){foreach($delay in @(0,1,7,80,255)){foreach($cancel in @($false,$true)){
 $value=[int](224-bor($data-shl14));$bag=VBag $creative $value $count
 $behavior=New-ObjectOf 'Game.SubsystemAdjustableDelayGateBlockBehavior';Set-Property $behavior 'SubsystemTerrain' $exSub;Set-Field $behavior 'm_project' $exSub.Project
 $before=@($bag.GetSlotValue(0),$bag.GetSlotCount(0));$behavior.OnEditInventoryItem($bag,0,$clothingPlayer)|Out-Null
 $d=VDialog;$slider=Read-Field $d 'm_delaySlider';$initial=Read-Field $d 'm_delay';$slider.Value=[single]$delay;Set-Property $slider 'IsSliding' $true;$d.Update();Set-Property $slider 'IsSliding' $false
 $label=(Read-Field $d 'm_delayLabel').Text;VClose $d $cancel
 $deItems+=,[ordered]@{creative=$creative;count=$count;data=$data;delay=$delay;cancel=$cancel;before=$before;initial=$initial;label=$label;after=@($bag.GetSlotValue(0),$bag.GetSlotCount(0))}
}}}}}

. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Gates','Wire','Switch','Lightbulbs')
foreach($id in @(133,139,141,224)){$blocks[$id].Initialize()}
$deWorld=@();$deClockType=$game.GetType('Game.SubsystemElectricity')
foreach($initialDelay in @(0,20,255)){foreach($delay in @(0,1,20,255)){foreach($cancel in @($false,$true)){
 foreach($chunk in @($exTerrain.AllocatedChunks)){$exTerrain.FreeChunk($chunk)}
 foreach($x in @(-1,0,1)){foreach($z in @(-1,0,1)){$chunk=$exTerrain.AllocateChunk([int]$x,[int]$z);$chunk.AreBehaviorsNotified=$true;$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
 $c=New-ObjectOf 'Game.SubsystemElectricity';Set-Property $c 'SubsystemTerrain' $exSub;Set-Property $c 'SubsystemTime' $clothingClock;Set-Property $c 'SubsystemAudio' $exAudio;Set-Field $c 'm_project' $exSub.Project
 $subs=Read-Field $exSub.Project 'm_subsystems';foreach($old in @($subs|Where-Object{$_.GetType()-eq$c.GetType()})){$subs.Remove($old)|Out-Null};$subs.Add($c)
 $initial=[int](224-bor((17-bor($initialDelay-shl5))-shl14));$wire=[int](133-bor(16-shl14));$initialValues=@((141-bor(9-shl14)),$wire,$initial,$wire,(139-bor(4-shl14)))
 foreach($x in 0..4){$exTerrain.SetCellValueFast($x,64,0,3);$exTerrain.SetCellValueFast($x,65,0,[int]$initialValues[$x]);$c.OnElectricElementBlockGenerated($x,65,0)}
 foreach($frame in 0..104){$old=$exTerrain.GetCellValue(4,65,0);$c.Update([single](1./30.));if($exTerrain.GetCellValue(4,65,0)-ne$old){$c.OnElectricElementBlockModified(4,65,0)}}
 $before=@(0..4|ForEach-Object{$exTerrain.GetCellValue($_,65,0)});$step=$c.CircuitStep
 $behavior=New-ObjectOf 'Game.SubsystemAdjustableDelayGateBlockBehavior';Set-Property $behavior 'SubsystemTerrain' $exSub;Set-Field $behavior 'm_project' $exSub.Project
 $behavior.OnEditBlock(2,65,0,[int]$before[2],$clothingPlayer)|Out-Null;$d=VDialog;$slider=Read-Field $d 'm_delaySlider';$slider.Value=[single]$delay;Set-Property $slider 'IsSliding' $true;$d.Update();Set-Property $slider 'IsSliding' $false;VClose $d $cancel
 $edited=$exTerrain.GetCellValue(2,65,0);if($edited-ne$before[2]){$c.OnElectricElementBlockModified(2,65,0)}
 $frames=@();foreach($frame in 0..99){
  $old=$exTerrain.GetCellValue(4,65,0);$c.Update([single](1./30.));if($exTerrain.GetCellValue(4,65,0)-ne$old){$c.OnElectricElementBlockModified(4,65,0)}
  $views=@();foreach($node in @((Read-Field $c 'm_electricElements').Keys)){
   $cells=@();foreach($cf in $node.CellFaces){$cells+=,@($cf.X,$cf.Y,$cf.Z,$cf.Face)}
   $view=[ordered]@{cells=$cells;output=$node.GetOutputVoltage(0);connections=$node.Connections.Count};if($node.GetType().Name-eq'AdjustableDelayGateElectricElement'){$view['history_count']=(Read-Field $node 'm_voltagesHistory').Count};$views+=,$view
  }
  $frames+=,[ordered]@{frame=$frame;step=$c.CircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int]$deClockType.GetField('SimulatedElectricElements',$sf).GetValue($null);values=@(0..4|ForEach-Object{$exTerrain.GetCellValue($_,65,0)});nodes=$views}
 }
 $deWorld+=,[ordered]@{initial_delay=$initialDelay;delay=$delay;cancel=$cancel;initial=$initialValues;before=$before;before_step=$step;edited=$edited;dt=[single](1./30.);frames=$frames}
}}}
$type=$game.GetType('Game.EditAdjustableDelayGateDialog')
foreach($delay in 0..255){
 $d=[Activator]::CreateInstance($type,@([int]$delay,$null));$slider=Read-Field $d 'm_delaySlider'
 $deLevels+=,[ordered]@{delay=$delay;slider=$slider.Value;text=(Read-Field $d 'm_delayLabel').Text;minus=(Read-Field $d 'm_minusButton').IsEnabled;plus=(Read-Field $d 'm_plusButton').IsEnabled}
 if($delay-eq0){
  $veRoot.Children.Add($d);$widgetType=$game.GetType('Game.Widget');$widgetType.GetMethod('Measure',$flags).Invoke($veRoot,@((Vec2 600 360)))|Out-Null;$widgetType.GetMethod('Arrange',$flags).Invoke($veRoot,@((Vec2 0 0),(Vec2 600 360)))|Out-Null
  foreach($w in @($slider,(Read-Field $slider 'm_canvasWidget'),(Read-Field $slider 'm_tabWidget'),(Read-Field $d 'm_minusButton'),(Read-Field $d 'm_plusButton'),(Read-Field $d 'm_delayLabel'),(Read-Field $d 'm_okButton'),(Read-Field $d 'm_cancelButton'))){$p=$w.GlobalTransform.Translation;$deLayout+=,[ordered]@{name=$w.Name;position=@($p.X,$p.Y);size=@($w.ActualSize.X,$w.ActualSize.Y)}}
  $veRoot.Children.Remove($d)|Out-Null
 }
 foreach($requested in @(-3,0,0.49,0.5,0.51,1.5,7.5,127.5,254.5,255,300)){$slider.Value=[single]$requested;$deQuant+=,[ordered]@{initial=$delay;requested=[single]$requested;actual=$slider.Value}}
 foreach($action in @('minus','plus','both')){
  $d=[Activator]::CreateInstance($type,@([int]$delay,$null));$minus=Read-Field (Read-Field $d 'm_minusButton') 'm_clickableWidget';$plus=Read-Field (Read-Field $d 'm_plusButton') 'm_clickableWidget'
  if($action-ne'plus'){Set-Property $minus 'IsClicked' $true};if($action-ne'minus'){Set-Property $plus 'IsClicked' $true};$d.Update()
  $deSteps+=,[ordered]@{initial=$delay;action=$action;delay=(Read-Field $d 'm_delay');text=(Read-Field $d 'm_delayLabel').Text;minus=(Read-Field $d 'm_minusButton').IsEnabled;plus=(Read-Field $d 'm_plusButton').IsEnabled}
 }
}
$assets=[ordered]@{};foreach($name in @('Dialogs/EditAdjustableDelayGateDialog.xml','Styles/ButtonStyle_Minus.xml','Styles/ButtonStyle_Plus.xml','Widgets/SliderContents.xml')){$path=Join-Path $root "assets/imported/$name";$assets[$name]=(Get-FileHash $path).Hash.ToLowerInvariant()}
$doc=[ordered]@{format='DELAY-EDITOR24/1';assemblies=$hashes;assets=$assets;scope='Unmodified original adjustable-delay inventory callbacks and real inventories, dialog constructor, slider setters and +/-/OK/Cancel Update, source layout. Original WARP fonts. Simultaneous +/- is a declared logic query, not a physical-mouse claim.';items=$deItems;levels=$deLevels;steps=$deSteps;quantization=$deQuant;layout=$deLayout;world=$deWorld}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();items=$deItems.Count;levels=$deLevels.Count;steps=$deSteps.Count;quantization=$deQuant.Count;world_courses=$deWorld.Count;world_frames=2400}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 8));$manifest|ConvertTo-Json
$device2.Dispose();$native.Dispose()
