[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/metabolism24'),[switch]$SetupOnly)
$metabolismSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_level_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_clothing.ps1')
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly -ReuseSetup
. (Join-Path $PSScriptRoot 'reference_vitals.ps1')
function Setup-Metabolism([string]$mode='Survival',[single]$food=.9,[single]$stamina=1){
 Setup-Vitals @{name='open';boxes=,@(-4,64,-4,4,64,4,3);temperature=12;humidity=12;rain=0;season=0} $mode
 $script:metaLevel=New-Blank 'Game.ComponentLevel';Set-Field $metaLevel 'm_componentPlayer' $clothingPlayer;Set-Field $metaLevel 'm_subsystemGameInfo' $clothingInfo;Set-Property $clothingPlayer 'ComponentLevel' $metaLevel
 $script:metaSick=New-ObjectOf 'Game.ComponentSickness';$script:metaFlu=New-ObjectOf 'Game.ComponentFlu';$script:metaSleep=New-ObjectOf 'Game.ComponentSleep';$script:metaMiner=New-Blank 'Game.ComponentMiner';$script:metaModel=New-Blank 'Game.ComponentHumanModel'
 foreach($p in @(@('ComponentSickness',$metaSick),@('ComponentFlu',$metaFlu),@('ComponentSleep',$metaSleep),@('ComponentMiner',$metaMiner),@('ComponentCreatureModel',$metaModel),@('ComponentLocomotion',$clothingLocomotion))){Set-Property $clothingPlayer $p[0] $p[1]}
 $script:metaFoodBar=New-ObjectOf 'Game.ValueBarWidget';Set-Property $clothingGui 'FoodBarWidget' $metaFoodBar
 $script:metaGuiAudio=Read-Field $clothingGui 'm_subsystemAudio'
 Set-Field $vitals 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 Set-Property $vitals 'Food' $food;Set-Property $vitals 'Stamina' $stamina;Set-Field $vitals 'm_lastFood' $food;Set-Field $vitals 'm_lastStamina' $stamina
 $script:metaSound=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Audio.Sound'));Set-Field $metaSound 'm_lock' ([object]::new());$metaSound.Volume=[single]1;$metaSound.Pitch=[single]1;Set-Field $vitals 'm_pantingSound' $metaSound
 $script:metaEyeHeight=[single]([single](65+[single](.875*[single]1.77))-[single]65)
 Set-Field $metaModel 'm_eyePosition' (Vec3 .5 ([single](65+$metaEyeHeight)) .5)
 $game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]1)
 $script:metaFoodMethod=$vitals.GetType().GetMethod('UpdateFood',$flags);$script:metaStaminaMethod=$vitals.GetType().GetMethod('UpdateStamina',$flags)
}
function Meta-Frame([double]$time,[single]$dt,[single[]]$walk,[single]$jump,[single]$depth,[single]$immersion,[bool]$standing,[bool]$digging,[bool]$sleeping,[switch]$DynamicBody){
 Set-Field $clothingClock 'm_gameTime' $time;Set-Field $clothingClock 'm_gameTimeDelta' $dt
 if(!$DynamicBody){
  Set-Property $clothingLocomotion 'LastWalkOrder' (Vec2 $walk[0] $walk[1]);Set-Property $clothingLocomotion 'LastJumpOrder' $jump;$clothingLocomotion.JumpOrder=[single]0
  Set-Property $clothingBody 'ImmersionDepth' $depth;Set-Property $clothingBody 'ImmersionFactor' $immersion;Set-Property $clothingBody 'StandingOnValue' $(if($standing){[Nullable[int]]3}else{$null})
 }
 Set-Property $metaMiner 'DigCellFace' $(if($digging){[Activator]::CreateInstance($game.GetType('Game.CellFace'),@(0,65,-2,0))}else{$null});Set-Field $metaSleep 'm_sleepStartTime' $(if($sleeping){[Nullable[double]]0}else{$null})
 $f=@($metaLevel.CalculateStrengthFactor($null),$metaLevel.CalculateSpeedFactor($null),$metaLevel.CalculateHungerFactor($null));Set-Property $metaLevel 'SpeedFactor' ([single]$f[1]);Set-Property $metaLevel 'HungerFactor' ([single]$f[2])
 (Read-Field $clothingMessages 'm_messages').Clear();$clothingMessages.Children.Clear();(Read-Field $metaGuiAudio 'm_queuedSounds').Clear()
 $metaFoodMethod.Invoke($vitals,@())|Out-Null
 # RealTime has no setter. Offset the original unmodified Stopwatch clock near
 # the intended time, and record a bounding window around the actual call.
 $target=100.125+$time
 $vitalEngineTime.GetField('m_startTicks',$sf).SetValue($null,([Nullable[long]]([Diagnostics.Stopwatch]::GetTimestamp()-[long]($target*[Diagnostics.Stopwatch]::Frequency))))
 $before=$vitalEngineTime.GetProperty('RealTime',$sf).GetValue($null);$oldDensity=$clothingBody.Density;$oldModifier=Read-Field $vitals 'm_densityModifierApplied';$oldVolume=$metaSound.Volume;$oldPitch=$metaSound.Pitch
 $metaStaminaMethod.Invoke($vitals,@())|Out-Null
 $after=$vitalEngineTime.GetProperty('RealTime',$sf).GetValue($null)
 $messages=@($clothingMessages.GetType().GetField('m_messages',$flags).GetValue($clothingMessages)|ForEach-Object{[ordered]@{text=$_.LabelWidget.Text;blinking=$_.Blinking}})
 $queued=@((Read-Field $metaGuiAudio 'm_queuedSounds')|ForEach-Object{$_.Name})
 $sat=[ordered]@{};foreach($e in (Read-Field $vitals 'm_satiation').GetEnumerator()|Sort-Object Key){$sat[[string]$e.Key]=$e.Value}
 $result=[ordered]@{food=$vitals.Food;stamina=$vitals.Stamina;last_food=(Read-Field $vitals 'm_lastFood');last_stamina=(Read-Field $vitals 'm_lastStamina');jump=$clothingLocomotion.JumpOrder;random=(Read-Field $vitals 'm_random').State;health=$vitalHealth.Health;food_flash=(Read-Field $metaFoodBar 'm_flashCount');food_bar=$metaFoodBar.Value;messages=$messages;queued=$queued;satiation=$sat;playing=([string]$metaSound.State-eq'Playing')}
 $probe=[ordered]@{before=$before;after=$after;density_before=$oldDensity;modifier_before=$oldModifier;density_after=$clothingBody.Density;modifier_after=(Read-Field $vitals 'm_densityModifierApplied');volume_before=$oldVolume;pitch_before=$oldPitch;volume=$metaSound.Volume;pitch=$metaSound.Pitch}
 return [ordered]@{factors=$f;state=$result;clock=$probe}
}
if($metabolismSetupOnly){return}
$cases=@(
 @{name='idle';ticks=120},@{name='bare-walk';ticks=3600;walk=1},@{name='shoes-walk';ticks=3600;walk=1;shoes=$true},
 @{name='crouch-walk';ticks=600;walk=.66},@{name='jump-taps';ticks=360;walk=.7;jumps=$true},
 @{name='water-idle';ticks=900;water=$true},@{name='water-walk';ticks=1200;water=$true;walk=1},@{name='submerged';ticks=600;water=$true;under=$true;stamina=.15},
 @{name='sick-walk';ticks=600;walk=1;sick=$true},@{name='flu-water';ticks=600;water=$true;walk=1;flu=$true},@{name='female-level10';ticks=600;walk=1;female=$true;level=10},
 @{name='land-pant-threshold';ticks=120;walk=1;stamina=.33},@{name='water-pant-threshold';ticks=120;water=$true;walk=1;stamina=.4},@{name='water-low';ticks=330;water=$true;stamina=.05},
 @{name='rest-low';ticks=180;stamina=.05},@{name='food-half';ticks=60;food=.5},@{name='food-quarter';ticks=60;food=.25},@{name='food-low';ticks=60;food=.1},
 @{name='starvation';ticks=160;food=.00001;dt=1;dig=$true},@{name='sleep-starving';ticks=60;food=0;sleep=$true;dt=1},@{name='dig-food';ticks=600;dig=$true},
 @{name='boundary-water-factor';ticks=120;factor_boundary=$true;stamina=.2},@{name='boundary-head-depth';ticks=120;depth_boundary=$true;stamina=.2},
 @{name='creative';ticks=60;mode='Creative';stamina=.1;food=.1;walk=1},@{name='harmless';ticks=60;mode='Harmless';stamina=.1;food=.1;walk=1},
 @{name='challenging';ticks=60;mode='Challenging';stamina=.1;food=.1;walk=1},@{name='cruel';ticks=60;mode='Cruel';stamina=.1;food=.1;walk=1},@{name='adventure';ticks=60;mode='Adventure';stamina=.1;food=.1;walk=1},
 @{name='mechanics-off';ticks=60;mechanics_off=$true;stamina=.1;food=.1;walk=1},@{name='mode-switch';ticks=120;stamina=.1;switch=$true}
)
$traces=[Collections.Generic.List[object]]::new();$clocks=[Collections.Generic.List[object]]::new()
foreach($case in $cases){
 $mode=if($case.mode){$case.mode}else{'Survival'};$food=[single]$(if($case.ContainsKey('food')){$case.food}else{.9});$stamina=[single]$(if($case.ContainsKey('stamina')){$case.stamina}else{1});$dt=[single]$(if($case.dt){$case.dt}else{1./30.})
 Setup-Metabolism $mode $food $stamina
 $clothingPlayer.PlayerData.Level=[single]$(if($case.level){$case.level}else{1});Set-Field $clothingPlayer.PlayerData 'm_playerClass' ([Enum]::ToObject($game.GetType('Game.PlayerClass'),[int][bool]$case.female))
 if($case.shoes){$clothing.SetClothes([Enum]::ToObject($slotType,3),[int[]]@(203-bor(29-shl14)))}
 Set-Field $metaSick 'm_sicknessDuration' ([single][int][bool]$case.sick);Set-Field $metaFlu 'm_fluDuration' ([single][int][bool]$case.flu);$clothingInfo.WorldSettings.AreAdventureSurvivalMechanicsEnabled=![bool]$case.mechanics_off
 $satiation=Read-Field $vitals 'm_satiation';$satiation.Add(2,[single]0.0001);$satiation.Add(3,[single]0.00041666668);$satiation.Add(9,[single]0.0004167);$satiation.Add(131,[single]0.1)
 $frames=[Collections.Generic.List[object]]::new();$clockFrames=[Collections.Generic.List[object]]::new()
 for($tick=1;$tick-le$case.ticks;$tick++){
  $time=[double]$tick*[double]$dt;$walk=[single[]]@(0,[single]$case.walk);$jump=[single][int]([bool]$case.jumps-and$tick%3-eq0);$depth=[single]$(if($case.under){2}else{0});$factor=[single]$(if($case.water){.8}else{0});$standing=![bool]$case.water
  if($case.factor_boundary){$factor=[single]$(if($tick-le60){.33}else{.33000004});$standing=$false}
  if($case.depth_boundary){$depth=[single]$(if($tick-le60){$metaEyeHeight}else{$metaEyeHeight+[single]0.000001})}
  if($case.switch-and$tick-eq61){$clothingInfo.WorldSettings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),'Creative')}
  $r=Meta-Frame $time $dt $walk $jump $depth $factor $standing ([bool]$case.dig) ([bool]$case.sleep)
  $frames.Add([ordered]@{time=$time;mode=[int]$clothingInfo.WorldSettings.GameMode;walk=$walk;jump=$jump;depth=$depth;immersion=$factor;standing=$standing;factors=$r.factors;state=$r.state});$clockFrames.Add($r.clock)
 }
 $layers=(Clothing-Snapshot).layers
 $traces.Add([ordered]@{name=$case.name;dt=$dt;initial_food=$food;initial_stamina=$stamina;level=$clothingPlayer.PlayerData.Level;female=[bool]$case.female;sick=[bool]$case.sick;flu=[bool]$case.flu;mechanics=![bool]$case.mechanics_off;sleeping=[bool]$case.sleep;digging=[bool]$case.dig;eye_height=$metaEyeHeight;layers=$layers;frames=$frames})
 $clocks.Add([ordered]@{name=$case.name;frames=$clockFrames});Write-Host "Executed original food/stamina $($case.name): $($frames.Count) frames"
}
$doc=[ordered]@{format='METABOLISM24/1';assemblies=$hashes;scope='Actual unmodified UpdateFood and UpdateStamina, actual level factors, GUI messages/notification queue, health, bar flash, satiation and RNG. Fixed previous locomotion orders/body context; excludes full Body/Level/VitalStats.Update, Eat and disease/sleep progression. Original RealTime uses offset Stopwatch without patching; nondeterministic clock/device/density observations are a separate probe, not part of deterministic core fixture.';traces=$traces}
foreach($entry in @(@('reference',$doc),@('clock-probe',([ordered]@{format='METABOLISM-CLOCK24/1';assemblies=$hashes;scope='Actual original RealTime bounds around UpdateStamina and actual Sound getters/density. No source voice/device playback. These timing observations are not claimed byte-reproducible.';traces=$clocks})))){
 $file=Join-Path $OutputDirectory ($entry[0]+'.json');[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $entry[1] -Depth 24 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
}
$manifest=[ordered]@{sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant();cases=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 6))
