[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/stats-inventory-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
# Explicit inspected defaults; do not invoke Initialize and its settings-file IO.
$game.GetType('Game.SettingsManager').GetProperty('MinimumDragDistance',$sf).SetValue($null,[single]10)
$game.GetType('Game.SettingsManager').GetProperty('MinimumHoldDuration',$sf).SetValue($null,[single].5)
$engine.GetType('Engine.Dispatcher').GetMethod('Initialize').Invoke($null,@())|Out-Null
$sourceWidgetType=$game.GetType('Game.Widget');$measure=$sourceWidgetType.GetMethod('Measure',$flags);$arrange=$sourceWidgetType.GetMethod('Arrange',$flags)
$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
$behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
foreach($i in 0..1023){$all[$i]=[Array]::CreateInstance($bt,0)};Set-Field $behaviors 'm_blockBehaviorsByContents' $all
$subs=Read-Field $exSub.Project 'm_subsystems';foreach($old in @($subs|Where-Object{$_.GetType()-eq$behaviors.GetType()})){$subs.Remove($old)|Out-Null};$subs.Add($behaviors);Set-Field $behaviors 'm_project' $exSub.Project
function Bag([bool]$creative){
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $exSub.Project
 Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
 $bag=New-ObjectOf $(if($creative){'Game.ComponentCreativeInventory'}else{'Game.ComponentInventory'});Set-Field $bag 'm_entity' $entity;(Read-Field $entity 'm_components').Add($bag)
 $slots=Read-Field $bag 'm_slots';foreach($i in 0..25){if($creative){$slots.Add(0)}else{$slots.Add([Activator]::CreateInstance($slotType))}}
 if($creative){Set-Property $bag 'OpenSlotsCount' ([int]26)}
 $bag.VisibleSlotsCount=7;$bag.AddSlotItems(0,9,5);$bag.AddSlotItems(1,3,2);$bag.AddSlotItems(2,9,39)
 Write-Host "Bag creative=$creative slots=$($bag.SlotsCount) capacity=$($bag.GetSlotCapacity(0,9)) count=$($bag.GetSlotCount(0))"
 return $bag
}
function Layout {
 $measure.Invoke($script:guiRoot,@((Vec2 1200 720)))|Out-Null
 $arrange.Invoke($script:guiRoot,@((Vec2 0 0),(Vec2 1200 720)))|Out-Null
}
function Input-Clear {$script:uiInput.Clear()}
function Point([int]$index){return Vec2 (380+72*$index) 684}
function Click([int]$index,[switch]$Special){
 Input-Clear;$p=Point $index;$segment=[Activator]::CreateInstance($game.GetType('Game.Segment2'),@($p,$p))
 Set-Property $script:uiInput $(if($Special){'SpecialClick'}else{'Click'}) $segment
 $script:cells[$index].Update();Input-Clear
}
function Hold([int]$index){
 Input-Clear;$p=Point $index;Set-Property $script:uiInput 'Tap' $p;Set-Property $script:uiInput 'Press' $p;$script:cells[$index].Update()
 Set-Property $script:uiInput 'Tap' $null;Set-Property $script:uiInput 'Hold' $p;$script:cells[$index].Update();Input-Clear
}
function Drag([int]$from,[int]$to,[bool]$single){
 Input-Clear;$p=Point $from;Set-Property $script:uiInput 'Tap' $p;Set-Property $script:uiInput 'Press' $p;$script:cells[$from].Update()
 Set-Property $script:uiInput 'Tap' $null;Set-Property $script:uiInput 'Drag' $p;Set-Property $script:uiInput 'DragMode' ([Enum]::Parse($game.GetType('Game.DragMode'),$(if($single){'SingleItem'}else{'AllItems'})))
 $script:cells[$from].Update();$script:dragHost.Update()
 $data=Read-Field $script:dragHost 'm_dragData';if(!$data){$hit=$script:cells[$from].HitTestGlobal($p);throw "Actual source did not begin drag: slot=$from count=$($script:bag.GetSlotCount($from)) focus=$(Read-Field $script:cells[$from] 'm_focus') hit=$($hit.GetType().FullName) pos=$($script:cells[$from].GlobalTransform.Translation) size=$($script:cells[$from].ActualSize)"};$count=if($data.DragMode.ToString()-eq'SingleItem'){1}else{$script:bag.GetSlotCount($from)}
 Set-Property $script:uiInput 'Drag' (Point $to);$script:dragHost.Update();Set-Property $script:uiInput 'Drag' $null;$script:dragHost.Update();Input-Clear
 return $count
}
function Snapshot([string]$op,[int]$dragCount=0){
 $slots=@();foreach($i in 0..6){$slots+=,@($script:bag.GetSlotValue($i),$script:bag.GetSlotCount($i))}
 return [ordered]@{op=$op;active=$script:bag.ActiveSlotIndex;split=$script:playerInput.SplitSourceSlotIndex;has_split=($null-ne$script:playerInput.SplitSourceInventory);slots=$slots;hidden_count=$script:hidden.GetSlotCount(0);drag_count=$dragCount}
}
$traces=@()
foreach($creative in @($false,$true)){
 $script:bag=Bag $creative;$script:hidden=Bag $false;$script:hidden.RemoveSlotItems(0,9999)|Out-Null
 $script:playerInput=New-ObjectOf 'Game.ComponentInput';Set-Property $clothingPlayer 'ComponentInput' $playerInput;Set-Property $clothingPlayer.PlayerData 'ComponentPlayer' $clothingPlayer
 Set-Property $sleepWidget 'PlayerData' $clothingPlayer.PlayerData
 $script:guiRoot=New-ObjectOf 'Game.CanvasWidget';$guiRoot.Size=Vec2 1200 720
 $script:uiInput=[Activator]::CreateInstance($game.GetType('Game.WidgetInput'),@([Enum]::ToObject($game.GetType('Game.WidgetInputDevice'),0)));$guiRoot.WidgetsHierarchyInput=$uiInput
 Set-Field $sleepWidget 'm_widgetsHierarchyInput' $uiInput;Set-Property $sleepWidget 'GuiWidget' $guiRoot
 $modal=New-ObjectOf 'Game.CanvasWidget';$guiRoot.Children.Add($modal);Set-Field $clothingGui 'm_modalPanelContainerWidget' $modal;Set-Field $clothingGui 'm_modalPanelAnimationData' $null;Set-Field $clothingGui 'm_componentPlayer' $clothingPlayer
 $clothingGui.ModalPanelWidget=$widget
 $script:cells=@();foreach($i in 0..6){
  $cell=New-ObjectOf 'Game.InventorySlotWidget';$cell.AssignInventorySlot($bag,$i);Set-Field $cell 'm_gameWidget' $sleepWidget
  $guiRoot.Children.Add($cell);$game.GetType('Game.CanvasWidget').GetMethod('SetPosition',$sf).Invoke($null,@($cell,(Vec2 (344+72*$i) 648)))|Out-Null;$script:cells+=,$cell
 }
 $hiddenCell=New-ObjectOf 'Game.InventorySlotWidget';$hiddenCell.AssignInventorySlot($hidden,0);$hiddenCell.IsVisible=$false;$guiRoot.Children.Add($hiddenCell)
 $script:dragHost=New-ObjectOf 'Game.DragHostWidget';$guiRoot.Children.Add($dragHost);foreach($cell in $cells){Set-Field $cell 'm_dragHostWidget' $dragHost};Layout
 $frames=@((Snapshot 'initial'));Click 6;$frames+=,(Snapshot 'click6');Click 0 -Special;$frames+=,(Snapshot 'special0_no_visible_other')
 Hold 0;$frames+=,(Snapshot 'hold0');Click 3;$frames+=,(Snapshot 'split0_to3');Click 0;$frames+=,(Snapshot 'cancel_split0')
 $count=Drag 0 2 $false;$frames+=,(Snapshot 'drag0_to2' $count)
 $count=Drag 2 4 $true;$frames+=,(Snapshot 'single2_to4' $count)
 Hold 2;$frames+=,(Snapshot 'hold2');Click 1;$frames+=,(Snapshot 'failed_split2_to1_selects1');$count=Drag 2 5 $false;$frames+=,(Snapshot 'split_drag2_to5' $count)
 $dialog=New-ObjectOf 'Game.Dialog';$dialog.Size=Vec2 300 200
 $game.GetType('Game.DialogsManager').GetMethod('ShowDialog',$sf).Invoke($null,@($guiRoot,$dialog))|Out-Null;Layout
 $hit=$cells[0].HitTestGlobal((Point 0));Click 0;$frame=Snapshot 'dialog_blocks_click';$frame['hit_type']=$hit.GetType().FullName;$frames+=,$frame
 $game.GetType('Game.DialogsManager').GetMethod('HideDialog',$sf).Invoke($null,@($dialog))|Out-Null
 $engine.GetType('Engine.Time').GetProperty('FrameDuration',$sf).SetValue($null,[single]1);$game.GetType('Game.DialogsManager').GetMethod('Update',$sf).Invoke($null,@())|Out-Null;Layout
 $frames+=,(Snapshot 'dialog_keeps_split');Click 6;$frames+=,(Snapshot 'split2_to6_after_dialog')
 $clothingGui.ModalPanelWidget=New-ObjectOf 'Game.CanvasWidget';$frames+=,(Snapshot 'modal_change_clears_split')
 $traces+=,[ordered]@{creative=$creative;frames=$frames};$guiRoot.Children.Clear()
}
$doc=[ordered]@{format='STATS-INVENTORY24/1';assemblies=$hashes;scope='Actual original InventorySlotWidget.Update/DragHostWidget.Update/DragDrop, hit testing, ComponentInput split setter, DialogsManager show/hide cover and ComponentGui modal setter. Actual VitalStatsWidget in a controlled Canvas root. Cached raw GameWidget supplies view-player identity only; no GameWidget ctor/full frame scheduler or physical input claim. Normalized WidgetInput properties supplied explicitly; sounds disabled and processing behaviors empty.';minimum_drag=$game.GetType('Game.SettingsManager').GetProperty('MinimumDragDistance',$sf).GetValue($null);minimum_hold=$game.GetType('Game.SettingsManager').GetProperty('MinimumHoldDuration',$sf).GetValue($null);traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress))
$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
$device2.Dispose();$native.Dispose()
