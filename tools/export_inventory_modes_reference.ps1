[CmdletBinding()]
param([string]$OutputDirectory)
$ErrorActionPreference='Stop'
trap { Write-Host $_.ScriptStackTrace; throw $_ }
if(!$OutputDirectory){$OutputDirectory=Join-Path $PSScriptRoot '../target/inventory-modes-reference'}
. (Join-Path $PSScriptRoot 'reference_world_browser_bootstrap.ps1')
$game.GetType('Game.DatabaseManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$vd=$entities.GetType('TemplatesDatabase.ValuesDictionary')
function Values{return ,([Activator]::CreateInstance($vd))}
function Raw([type]$type){[Runtime.Serialization.FormatterServices]::GetUninitializedObject($type)}
# The canonical creative catalog is independently executed in creative24. Here
# an explicitly empty AirBlock registry isolates open-slot Save/Load behavior.
$air=New-ObjectOf 'Game.AirBlock';$air.DefaultCreativeData=-1
$blocks=[Array]::CreateInstance($game.GetType('Game.Block'),1024)
for($i=0;$i-lt1024;$i++){$blocks[$i]=$air}
$game.GetType('Game.BlocksManager').GetField('m_blocks',$sf).SetValue($null,$blocks)
function Slot-Values([int]$value,[int]$count){$slot=Values;$slot['Contents']=$value;$slot['Count']=$count;return ,$slot}
function Normal-Values {
 $v=Values;$v['SlotsCount']=26;$v['ActiveSlotIndex']=3;$slots=Values
 $slots['Slot0']=Slot-Values 9 12;$slots['Slot3']=Slot-Values 21 4;$slots['Slot10']=Slot-Values (37-bor(7-shl14)) 1
 $v['Slots']=$slots;return ,$v
}
function Creative-Values {
 $v=Values;$v['OpenSlotsCount']=26;$v['ActiveSlotIndex']=5;$v['CategoryIndex']=3;$v['PageIndex']=2;$slots=Values
 $slots['Slot0']=Slot-Values 3 0;$slots['Slot5']=Slot-Values 89 0;$slots['Slot10']=Slot-Values (37-bor(2-shl14)) 0
 $v['Slots']=$slots;return ,$v
}
function Read-Inventory($inventory){
 $slots=@();for($n=0;$n-lt26;$n++){$slots+=,[ordered]@{value=$inventory.GetSlotValue($n);count=$inventory.GetSlotCount($n)}}
 $creative=$inventory.GetType().FullName-eq'Game.ComponentCreativeInventory'
 return [ordered]@{creative=$creative;selected=$inventory.ActiveSlotIndex;category=$(if($creative){$inventory.CategoryIndex}else{0});page=$(if($creative){$inventory.PageIndex}else{0});slots=$slots}
}
function Select-Inventory([int]$mode,[bool]$player,$normal,$creative){
 $project=Raw ($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 foreach($type in @('SubsystemTerrain','SubsystemBodies','SubsystemMovingBlocks','SubsystemGameInfo','SubsystemTime','SubsystemAudio','SubsystemSoundMaterials','SubsystemBlockBehaviors')){
  $sub=New-Blank ('Game.'+$type);Set-Field $sub 'm_project' $project;$subs.Add($sub)
  if($type-eq'SubsystemGameInfo'){$settings=New-ObjectOf 'Game.WorldSettings';$settings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode);$settings.OriginalSerializationVersion='2.4';Set-Field $sub '<WorldSettings>k__BackingField' $settings}
 }
 Set-Field $project 'm_subsystems' $subs
 $entity=Raw ($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
 $components=[Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType)
 foreach($component in @($normal,$creative,(New-Blank $(if($player){'Game.ComponentPlayer'}else{'Game.ComponentCreature'})))){Set-Field $component 'm_entity' $entity;$components.Add($component)}
 Set-Field $entity 'm_components' $components
 $miner=New-ObjectOf 'Game.ComponentMiner';Set-Field $miner 'm_entity' $entity
 $v=Values;$v['AttackPower']=[single]1;$v['AutoInteractRate']=[single]2
 $miner.GetType().GetMethod('Load',$flags).Invoke($miner,@($v,$null))|Out-Null
 return $miner.Inventory
}
$normalValues=Normal-Values;$creativeValues=Creative-Values;$cases=@()
foreach($mode in @(2,0,3,0,1,5,2,4,0,5,1,0)){
 $normal=New-ObjectOf 'Game.ComponentInventory';$creative=New-ObjectOf 'Game.ComponentCreativeInventory'
 $normal.GetType().GetMethod('Load',$flags).Invoke($normal,@($normalValues,$null))|Out-Null
 $creative.GetType().GetMethod('Load',$flags).Invoke($creative,@($creativeValues,$null))|Out-Null
 $active=Select-Inventory $mode $true $normal $creative
 $cases+=,[ordered]@{mode=$mode;active=(Read-Inventory $active);normal=(Read-Inventory $normal);creative=(Read-Inventory $creative)}
 $normalSaved=Values;$creativeSaved=Values
 $normal.GetType().GetMethod('Save',$flags).Invoke($normal,@($normalSaved,$null))|Out-Null
 $creative.GetType().GetMethod('Save',$flags).Invoke($creative,@($creativeSaved,$null))|Out-Null
 $normalSaved['SlotsCount']=26;$creativeSaved['OpenSlotsCount']=26
 $normalValues=$normalSaved;$creativeValues=$creativeSaved
}
$npc=@();foreach($mode in 0..5){$npc+=,[ordered]@{mode=$mode;active_type=(Select-Inventory $mode $false $normal $creative).GetType().FullName}}
$doc=[ordered]@{format='INVENTORY-MODES24/1';assemblies=$hashes;scope='Actual original ComponentMiner.Load selection, both component Load/Save and 12 paired dictionary roundtrips. Supplied project/subsystems/component references and empty AirBlock registry; canonical creative catalog is separately covered by creative24. No methods patched, no live world IO or permission to leave Cruel claimed.';cases=$cases;npc=$npc}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),($doc|ConvertTo-Json -Depth 15 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
Write-Host "Captured $($cases.Count) dual inventory roundtrips and $($npc.Count) NPC selections."
