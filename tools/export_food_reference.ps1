[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/food-reference-work'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_metabolism_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Setup-Food([single]$food,[bool]$sick,[int]$seed=42){
 Setup-Metabolism 'Survival' $food 1
 Set-Field $clothingPlayer 'm_subsystemPlayerStats' (New-ObjectOf 'Game.SubsystemPlayerStats')
 Set-Field $metaSick 'm_componentPlayer' $clothingPlayer;Set-Field $metaSick 'm_subsystemTime' $clothingClock
 # Bound the nausea branch to a real, recently vomiting, low-health player. This
 # runs the original moan/greenout branch without spawning GPU puke particles or
 # executing unrelated delayed injury. Full sickness progression is separate.
 Set-Field $metaSick 'm_lastPukeTime' ([Nullable[double]]0);Set-Field $metaSick 'm_lastMessageTime' ([Nullable[double]]0)
 Set-Field $metaSick 'm_sicknessDuration' ([single]$(if($sick){123}else{0}))
 Set-Field $clothingClock 'm_gameTime' ([double]10);Set-Property $vitalHealth 'Health' ([single]0.05)
 Set-Field $vitals 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed)))
 (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($clothingBody.Position)
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
}
function Food-Snapshot {
 $sat=[ordered]@{};foreach($e in (Read-Field $vitals 'm_satiation').GetEnumerator()|Sort-Object Key){$sat[[string]$e.Key]=$e.Value}
 $messages=@((Read-Field $clothingMessages 'm_messages')|ForEach-Object{[ordered]@{text=$_.LabelWidget.Text;blinking=$_.Blinking}})
 $sounds=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;volume=$_.Volume;pitch=$_.Pitch;time=$_.Time}})
 return [ordered]@{food=$vitals.Food;random=(Read-Field $vitals 'm_random').State;satiation=$sat;sickness=(Read-Field $metaSick 'm_sicknessDuration');greenout=(Read-Field $metaSick 'm_greenoutDuration');last_nausea=(Read-Field $metaSick 'm_lastNauseaTime');food_items_eaten=$clothingPlayer.PlayerStats.FoodItemsEaten;times_sick=$clothingPlayer.PlayerStats.TimesWasSick;messages=$messages;sounds=$sounds}
}
Write-Host ('Source ProcessSlotItems bucket test: '+$game.ManifestModule.ResolveType(0x0200016c).FullName)
$blocks=$game.GetType('Game.BlocksManager').GetProperty('Blocks',$sf).GetValue($null)
$metadata=[Collections.Generic.List[object]]::new();$foods=[Collections.Generic.List[int]]::new()
foreach($id in 0..299){foreach($data in @(0,1,2,3,15,63,127,255,1023,2047,32767,65535,131071)){
 $value=$id-bor($data-shl14);$b=$blocks[$id];try{$n=$b.GetNutritionalValue($value);$p=$b.GetSicknessProbability($value)}catch{$metadata.Add([ordered]@{value=$value;exception=$_.Exception.GetBaseException().GetType().FullName});continue}
 $metadata.Add([ordered]@{value=$value;nutrition=$n;sickness=$p;food_bucket=$game.ManifestModule.ResolveType(0x0200016c).IsInstanceOfType($b)})
 if($data-eq0-and$n-gt0){$foods.Add($id)}
}}
$cases=[Collections.Generic.List[object]]::new()
foreach($id in $foods){foreach($food in @([single]0,[single]0.5,[single]0.85,[single]0.97999996,[single]0.98,[single]1)){foreach($sick in @($false,$true)){
 Setup-Food $food $sick
 $initial=Food-Snapshot;$ok=$vitals.Eat($id);$cases.Add([ordered]@{value=$id;initial=$initial;accepted=$ok;after=(Food-Snapshot)})
}}}
# Include non-food values, packed food data and hard probability/satiation branches.
foreach($value in @(0,9,90,203,(88-bor(3-shl14)),(131-bor(1-shl14)),(129-bor(15-shl14)))){Setup-Food .1 $false;$initial=Food-Snapshot;$ok=$vitals.Eat($value);$cases.Add([ordered]@{value=$value;initial=$initial;accepted=$ok;after=(Food-Snapshot)})}
$traces=[Collections.Generic.List[object]]::new()
foreach($id in $foods){
 Setup-Food 0 $false
 $frames=[Collections.Generic.List[object]]::new()
 foreach($i in 1..10){
  # Hunger is an explicit input between Eats, not a patched food method.
  Set-Property $vitals 'Food' ([single]0)
  (Read-Field $clothingMessages 'm_messages').Clear();$clothingMessages.Children.Clear();(Read-Field $exAudio 'm_queuedSounds').Clear()
  $ok=$vitals.Eat($id);$frames.Add([ordered]@{accepted=$ok;after=(Food-Snapshot)})
 }
 $traces.Add([ordered]@{value=$id;food_before_each=[single]0;frames=$frames})
}
$processing=[Collections.Generic.List[object]]::new()
$widget=New-Blank 'Game.InventorySlotWidget';$drag=$widget.GetType().GetMethod('HandleDragDrop',$flags);$move=$widget.GetType().GetMethod('HandleMoveItem',$flags)
$slotClass=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
foreach($value in @(88,89,110,251,239,(110-bor(3-shl14)))){foreach($count in @(1,5)){foreach($single in @($false,$true)){foreach($split in @($false,$true)){foreach($food in @([single]0,[single]0.98)){
 Setup-Food $food $false
 # Disable the original AudioManager's desktop playback at the public setting;
 # the unmodified Eat still advances its own pitch/probability random stream.
 $game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $exSub.Project;Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
 $creative=$count-gt1-and$blocks[$value-band1023].MaxStacking-lt$count
 if($creative){
  $bag=New-ObjectOf 'Game.ComponentCreativeInventory';Set-Field $bag 'm_entity' $entity
  $settings=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('MalePlayer',$true))['CreativeInventory'];$bag.GetType().GetMethod('Load',$flags).Invoke($bag,@($settings,$null))|Out-Null
  $sourceSlot=0;$bag.AddSlotItems($sourceSlot,$value,1)
 }else{
  $bag=New-ObjectOf 'Game.ComponentInventory';Set-Field $bag 'm_entity' $entity;Set-Field $bag 'm_visibleSlotsCount' ([int]7)
  $slots=Read-Field $bag 'm_slots';foreach($i in 0..25){$slots.Add([Activator]::CreateInstance($slotClass))}
  $sourceSlot=10;$bag.AddSlotItems($sourceSlot,$value,$count)
 }
 $sourceCount=$bag.GetSlotCount($sourceSlot);$initial=Food-Snapshot
 if($split){$ok=$move.Invoke($widget,@($bag,[int]$sourceSlot,$clothing,[int]1,[int]$(if($single){1}else{2147483647})))}
 else{$ok=$drag.Invoke($widget,@($bag,[int]$sourceSlot,[Enum]::Parse($game.GetType('Game.DragMode'),$(if($single){'SingleItem'}else{'AllItems'})),$clothing,[int]1))}
 $processing.Add([ordered]@{value=$value;count=$sourceCount;creative=$creative;single=$single;split=$split;initial=$initial;accepted=$ok;source=@($bag.GetSlotValue($sourceSlot),$bag.GetSlotCount($sourceSlot));clothes=(Clothing-Snapshot);after=(Food-Snapshot)})
}}}}}
$eggRows=@();$eggTypes=Read-Field $blocks[118] 'm_eggTypes'
for($i=0;$i-lt$eggTypes.Count;$i++){foreach($cooked in @(0,1)){$value=118-bor(($i*16+$cooked)-shl14);$eggRows+=,[ordered]@{value=$value;nutrition=$blocks[118].GetNutritionalValue($value);sickness=$blocks[118].GetSicknessProbability($value)}}}
$properties=[ordered]@{format='FOODPROPERTIES24/1';assemblies=$hashes;scope='Actual default block getters for IDs 0..299; other IDs use Air. Egg types sampled cooked and raw; packed pumpkin size follows actual GetSize.';blocks=@($metadata|Where-Object{$_.value-lt1024});eggs=$eggRows}
$doc=[ordered]@{format='FOOD24/1';assemblies=$hashes;scope='Unmodified ComponentVitalStats.Eat and real InventorySlotWidget/ComponentClothing processing. Messages, own RNG, PlayerStats and StartSickness are real. Sick successful-eat nausea runs the real recently-puked low-health branch at game time 10; full Sickness.Update, puke particles, delayed injury and held-use behavior are separate. Desktop audio disabled for widget processing through public SoundsVolume=0; Eat-only snapshots capture any actual queued sounds without claiming device playback.';food_bucket_type=$game.ManifestModule.ResolveType(0x0200016c).FullName;metadata=$metadata;cases=$cases;traces=$traces;processing=$processing}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'eat.json'),($doc|ConvertTo-Json -Depth 40 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'properties.json'),($properties|ConvertTo-Json -Depth 24 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
Write-Host "Exported original food metadata=$($metadata.Count) cases=$($cases.Count) traces=$($traces.Count) processing=$($processing.Count) eggRows=$($eggRows.Count)"
