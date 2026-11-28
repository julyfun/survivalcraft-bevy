[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/sleep-reference'),[switch]$SetupOnly)
$sleepSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_metabolism_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.ContentManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
Initialize-ReferenceShapes -ExtraModels @('Torch','WoodenLadder');$blocks[31].Initialize();$blocks[59].Initialize()
function Setup-Sleep([string]$mode='Survival',[single]$rest=.9){
 Setup-Metabolism $mode .9 1
 Set-Field $clothingGui 'm_subsystemAudio' $exAudio;Set-Field $exAudio 'm_subsystemTime' $clothingClock
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 (Read-Field $exAudio 'm_listenerPositions').Add($clothingBody.Position)
 Set-Field $clothingPlayer 'm_subsystemPlayerStats' (New-ObjectOf 'Game.SubsystemPlayerStats')
 $script:sleepPlayers=New-ObjectOf 'Game.SubsystemPlayers';$script:sleepUpdates=New-ObjectOf 'Game.SubsystemUpdate';$script:sleepDay=New-ObjectOf 'Game.SubsystemTimeOfDay'
 Set-Field $sleepDay 'm_subsystemGameInfo' $clothingInfo;$sleepDay.GetType().GetMethod('UpdateStarts',$flags).Invoke($sleepDay,@())|Out-Null
 Set-Property $vitals 'Sleep' $rest;Set-Field $vitals 'm_lastSleep' $rest
 $script:sleepInput=[Activator]::CreateInstance($game.GetType('Game.WidgetInput'),@([Enum]::ToObject($game.GetType('Game.WidgetInputDevice'),0)))
 $script:sleepWidget=New-Blank 'Game.GameWidget';Set-Field $sleepWidget 'm_widgetsHierarchyInput' $sleepInput;Set-Field $clothingPlayer.PlayerData 'm_gameWidget' $sleepWidget
 Set-Property $clothingPlayer.PlayerData 'SpawnPosition' (Vec3 -1 22 -3)
 $subs=Read-Field $exSub.Project 'm_subsystems'
 foreach($old in @($subs|Where-Object{$_.GetType().FullName-eq'Game.SubsystemTime'-and$_-ne$clothingClock})){$subs.Remove($old)|Out-Null}
 foreach($sub in @($sleepPlayers,$sleepUpdates,$sleepDay,$clothingInfo,$clothingClock,$sky)){
  if(!$subs.Contains($sub)){$subs.Add($sub)};Set-Field $sub 'm_project' $exSub.Project
 }
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'))
 Set-Field $entity 'm_project' $exSub.Project;Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType))
 (Read-Field $entity 'm_components').Add($clothingPlayer)
 foreach($component in @($clothingPlayer,$metaSleep)){Set-Field $component 'm_entity' $entity}
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$values.SetValue('SleepStartTime',[double]0);$values.SetValue('AllowManualWakeUp',$false)
 $metaSleep.GetType().GetMethod('Load',$flags).Invoke($metaSleep,@($values,$null))|Out-Null
 Set-Property $clothingInfo 'TotalElapsedGameTime' ([double]100)
 Set-Property $clothingInfo 'TotalElapsedGameTimeDelta' ([single]0)
 Set-Property $clothingClock 'FixedTimeStep' $null;Set-Field $clothingClock 'm_gameTimeFactor' ([single]1)
 Set-Field $clothingClock 'm_subsystemPlayers' $sleepPlayers;Set-Field $clothingClock 'm_subsystemUpdate' $sleepUpdates
 (Read-Field $sleepPlayers 'm_componentPlayers').Add($clothingPlayer)
 $queueField=$clothingClock.GetType().GetField('m_delayedExecutionsRequests',$flags)
 $script:sleepQueue=[Activator]::CreateInstance($queueField.FieldType);$queueField.SetValue($clothingClock,$sleepQueue)
 $script:sleepVitalMethod=$vitals.GetType().GetMethod('UpdateSleep',$flags)
}
function Clear-SleepOutput{
 (Read-Field $clothingMessages 'm_messages').Clear();$clothingMessages.Children.Clear();(Read-Field $exAudio 'm_queuedSounds').Clear()
 Set-Property $vitalOverlays 'BlackoutFactor' ([single]0);Set-Property $vitalOverlays 'Message' $null;Set-Property $vitalOverlays 'MessageFactor' ([single]0)
 Set-Property $vitalOverlays 'FloatingMessage' $null;Set-Property $vitalOverlays 'FloatingMessageFactor' ([single]0)
}
function Set-SleepTime([double]$time,[single]$dt,[double]$age,[single]$frame){
 Set-Field $clothingClock 'm_gameTime' $time;Set-Field $clothingClock 'm_gameTimeDelta' $dt
 Set-Property $clothingInfo 'TotalElapsedGameTime' $age;Set-Property $clothingInfo 'TotalElapsedGameTimeDelta' $dt
 $vitalEngineTime.GetProperty('FrameStartTime',$sf).SetValue($null,$time);$vitalEngineTime.GetProperty('FrameDuration',$sf).SetValue($null,$frame)
 $i=0;while($i-lt$sleepQueue.Count){$r=$sleepQueue[$i];if($r.GameTime-ge0-and$time-ge$r.GameTime){$sleepQueue.RemoveAt($i);$r.Action.Invoke()}else{$i++}}
}
function Sleep-Snapshot{
 $p=$clothingPlayer.PlayerData.SpawnPosition
 return [ordered]@{rest=$vitals.Sleep;last_rest=(Read-Field $vitals 'm_lastSleep');start=(Read-Field $metaSleep 'm_sleepStartTime');factor=$metaSleep.SleepFactor;manual=(Read-Field $metaSleep 'm_allowManualWakeUp');min_wetness=(Read-Field $metaSleep 'm_minWetness');message_factor=(Read-Field $metaSleep 'm_messageFactor');sleeping=$metaSleep.IsSleeping;blackout_duration=(Read-Field $vitals 'm_sleepBlackoutDuration');blackout=(Read-Field $vitals 'm_sleepBlackoutFactor');overlay=$vitalOverlays.BlackoutFactor;floating=$vitalOverlays.FloatingMessage;floating_factor=$vitalOverlays.FloatingMessageFactor;message=$vitalOverlays.Message;overlay_message_factor=$vitalOverlays.MessageFactor;random=(Read-Field $vitals 'm_random').State;spawn=@($p.X,$p.Y,$p.Z);went=$clothingPlayer.PlayerStats.TimesWentToSleep;slept=$clothingPlayer.PlayerStats.TimeSlept;input_any=$sleepInput.Any;moan_time=(Read-Field $vitalSounds 'm_lastSoundTime');moan_random=(Read-Field $vitalSounds 'm_random').State;messages=@((Read-Field $clothingMessages 'm_messages')|ForEach-Object{[ordered]@{text=$_.LabelWidget.Text;blinking=$_.Blinking}});queued=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{$_.Name});pending=@($sleepQueue|ForEach-Object{[ordered]@{at=$_.GameTime;method=$_.Action.Method.Name}})}
}
if($sleepSetupOnly){return}
# Execute real terrain rays, not a supplied shelter boolean. Start with an actual
# 3x3 solid roof; then open each ray's cell and exercise original block shapes.
Setup-Sleep
Set-Property $clothingBody 'StandingOnValue' ([Nullable[int]]2)
for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$exTerrain.SetCellValueFast($x,68,$z,3)}}
$eligibility=[Collections.Generic.List[object]]::new()
function Check-Sleep([string]$name){
 $args=[object[]]@('');$ok=$metaSleep.GetType().GetMethod('CanSleep').Invoke($metaSleep,$args)
 $p=$clothingBody.Position
 $roof=@();for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$roof+=,$exTerrain.GetCellValue($x,68,$z)}}
 $eligibility.Add([ordered]@{name=$name;standing=$clothingBody.StandingOnValue;depth=$clothingBody.ImmersionDepth;rest=$vitals.Sleep;wetness=$vitals.Wetness;position=@($p.X,$p.Y,$p.Z);roof=$roof;allowed=$ok;reason=$args[0]})
}
Check-Sleep 'sheltered'
Set-Property $clothingBody 'StandingOnValue' $null;Check-Sleep 'airborne';Set-Property $clothingBody 'StandingOnValue' ([Nullable[int]]2)
foreach($depth in @(0,.0000001)){Set-Property $clothingBody 'ImmersionDepth' ([single]$depth);Check-Sleep "depth-$depth"};Set-Property $clothingBody 'ImmersionDepth' ([single]0)
foreach($rest in @(.99,.9900001,1)){Set-Property $vitals 'Sleep' ([single]$rest);Check-Sleep "rest-$rest"};Set-Property $vitals 'Sleep' ([single]0.9)
foreach($wet in @(.95,.9500001,1)){Set-Property $vitals 'Wetness' ([single]$wet);Check-Sleep "wetness-$wet"};Set-Property $vitals 'Wetness' ([single]0)
for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$exTerrain.SetCellValueFast($x,68,$z,0);Check-Sleep "roof-hole-$x-$z";$exTerrain.SetCellValueFast($x,68,$z,3)}}
$suitability=@();for($value=0;$value-lt1024;$value++){$suitability+=,$blocks[$value].SleepSuitability}
foreach($value in @(0,1,2,3,4,7,8,18,21,62,92,104,209)){
 Set-Property $clothingBody 'StandingOnValue' ([Nullable[int]]$value);Check-Sleep "standing-$value"
}
Set-Property $clothingBody 'StandingOnValue' ([Nullable[int]]2)
foreach($value in @(0,3,15,18,20,28,31,59,61,104,209)){
 Write-Host "Executing roof ray block $value ($($blocks[$value].GetType().Name))"
 for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$exTerrain.SetCellValueFast($x,68,$z,$value)}};Check-Sleep "roof-block-$value"
}
$cases=@(
 @{name='awake-depletion';rest=.5001;frames=120},@{name='tired-threshold';rest=.33001;frames=90},@{name='falling-threshold';rest=.20001;frames=90},
 @{name='faint-threshold';rest=.07501;frames=1200},@{name='unconscious';rest=.00001;frames=480},
 @{name='swimming';rest=.1;immersion=.05000001;frames=120},@{name='immersion-boundary';rest=.1;immersion=.05;frames=120},
 @{name='attacked-rest-suppression';rest=.1;last_attack=0;frames=360},
 @{name='manual-early-boundary';rest=.3;sleep=$true;manual=$true;frames=390;input=300},
 @{name='manual-dialog';rest=.3;sleep=$true;manual=$true;frames=390;input=330;dialog=$true},
 @{name='automatic-day';rest=.3;sleep=$true;frames=5500},@{name='automatic-night';rest=.3;sleep=$true;frames=5500;night=$true},
 @{name='creative-sleep';rest=.3;sleep=$true;frames=5500;mode='Creative'},@{name='mechanics-off';rest=.1;off=$true;frames=120},
 @{name='wet-wake';rest=.3;sleep=$true;frames=150;wet_frame=95},@{name='too-exhausted-wet';rest=.1;sleep=$true;frames=150;wet_frame=50},
 @{name='hurt-wake';rest=.6;sleep=$true;frames=150;hurt=40},@{name='hurt-low-health';rest=.1;sleep=$true;frames=150;hurt=40;health=.49},
 @{name='hurt-exhausted';rest=.1;sleep=$true;frames=150;hurt=40},@{name='dead-sleeper';rest=.3;sleep=$true;frames=120;health=0},
 @{name='attacked-wake';rest=.3;sleep=$true;frames=150;attack=45},@{name='attacked-exhausted';rest=.25;sleep=$true;frames=150;attack=45},
 @{name='explicit-repeat-sleep';rest=.3;sleep=$true;manual=$true;frames=150;repeat=20;wake=100},
 @{name='fast-step-context';rest=.3;sleep=$true;frames=3800;dt=.05;frame=.016666668}
)
$traces=[Collections.Generic.List[object]]::new()
foreach($case in $cases){
 $mode=if($case.mode){$case.mode}else{'Survival'};Setup-Sleep $mode ([single]$case.rest)
 if($case.off){$clothingInfo.WorldSettings.AreAdventureSurvivalMechanicsEnabled=$false}
 if($case.night){$clothingInfo.WorldSettings.TimeOfDayMode=[Enum]::Parse($game.GetType('Game.TimeOfDayMode'),'Night')}
 Set-Property $vitalHealth 'Health' ([single]$(if($case.ContainsKey('health')){$case.health}else{1}))
 Set-Property $clothingBody 'ImmersionFactor' ([single]$case.immersion)
 Set-Field $vitals 'm_lastAttackedTime' $(if($case.ContainsKey('last_attack')){[Nullable[double]]$case.last_attack}else{$null})
 if($case.sleep){$metaSleep.Sleep([bool]$case.manual)}
 $dialog=$null;if($case.dialog){$dialog=New-Blank 'Game.Dialog';Set-Property $dialog 'ParentWidget' $sleepWidget;($game.GetType('Game.DialogsManager').GetField('m_dialogs',$sf).GetValue($null)).Add($dialog)}
 $initial=Sleep-Snapshot;$frames=[Collections.Generic.List[object]]::new();$dt=[single]$(if($case.dt){$case.dt}else{1./30.});$frame=[single]$(if($case.frame){$case.frame}else{$dt});$time=[double]0
 for($i=1;$i-le$case.frames;$i++){
  Clear-SleepOutput;$time+=[double]$dt;Set-SleepTime $time $dt (100+$time) $frame
  Set-Property $sleepInput 'Any' ([bool]($case.input-and$i-ge$case.input));Set-Property $vitalHealth 'HealthChange' ([single]$(if($i-eq$case.hurt){-.01}else{0}))
  if($i-eq$case.wet_frame){Set-Property $vitals 'Wetness' ([single]0.05000001)}
  if($i-eq$case.repeat){$metaSleep.Sleep($false)}
  if($i-eq$case.wake){$metaSleep.WakeUp()}
  if($i-eq$case.attack){(Read-Field $vitalHealth 'Attacked').DynamicInvoke([object[]]@($null))|Out-Null}
  # Stable chosen order for the same original Default group, not a claim about
  # object-hash order in a full native game: VitalStats.UpdateSleep then Sleep.Update.
  $sleepVitalMethod.Invoke($vitals,@())|Out-Null;$metaSleep.Update($dt)
  $frames.Add([ordered]@{time=$time;age=(100+$time);dt=$dt;frame=$frame;health=$vitalHealth.Health;change=$vitalHealth.HealthChange;wetness=$vitals.Wetness;day=$sleepDay.TimeOfDay;input=[bool]($case.input-and$i-ge$case.input);dialog=[bool]$case.dialog;attack=($i-eq$case.attack);repeat=($i-eq$case.repeat);wake=($i-eq$case.wake);after=(Sleep-Snapshot)})
 }
 if($dialog){($game.GetType('Game.DialogsManager').GetField('m_dialogs',$sf).GetValue($null)).Remove($dialog)|Out-Null}
 $saved=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$metaSleep.GetType().GetMethod('Save',$flags).Invoke($metaSleep,@($saved,$null))|Out-Null
 $loaded=New-ObjectOf 'Game.ComponentSleep';Set-Field $loaded 'm_entity' (Read-Field $metaSleep 'm_entity');$loaded.GetType().GetMethod('Load',$flags).Invoke($loaded,@($saved,$null))|Out-Null
 $restored=[ordered]@{keys=@($saved.Keys|Sort-Object);start=$saved['SleepStartTime'];manual=$saved['AllowManualWakeUp'];sleeping=$loaded.IsSleeping;factor=$loaded.SleepFactor;min_wetness=(Read-Field $loaded 'm_minWetness');message_factor=(Read-Field $loaded 'm_messageFactor')}
 $traces.Add([ordered]@{name=$case.name;mode=[int]$clothingInfo.WorldSettings.GameMode;mechanics=$clothingInfo.WorldSettings.AreAdventureSurvivalMechanicsEnabled;immersion=$clothingBody.ImmersionFactor;last_attack=$(if($case.ContainsKey('last_attack')){$case.last_attack}else{$null});day_start=$sleepDay.DayStart;dusk_start=$sleepDay.DuskStart;initial=$initial;frames=$frames;component_save_load=$restored})
 Write-Host "Executed original sleep $($case.name): $($frames.Count) frames"
}
$boundaries=[Collections.Generic.List[object]]::new()
foreach($seconds in @(5,5.000001,10,10.000001,180,180.000001)){
 foreach($manual in @($false,$true)){
  Setup-Sleep 'Survival' 1;$metaSleep.Sleep($manual);Clear-SleepOutput;Set-SleepTime $seconds ([single]0) (100+$seconds) ([single]0.033333335)
  Set-Property $sleepInput 'Any' $true;$metaSleep.Update([single]0)
  $boundaries.Add([ordered]@{seconds=$seconds;manual=$manual;day=$sleepDay.TimeOfDay;after=(Sleep-Snapshot)})
 }
}
# These calls execute the real next-frame policy. Their players and GUI contexts
# are controlled; no source Updateable scheduler or OS input loop is substituted.
$timeCases=[Collections.Generic.List[object]]::new()
foreach($players in @(@('awake'),@('sleep'),@('sleep','awake'),@('sleep','dead'),@('sleep','sleep'),@('dead','dead'),@('menu'),@('sleep-menu'),@('menu','awake'),@())){
 Setup-Sleep;$list=Read-Field $sleepPlayers 'm_componentPlayers';$list.Clear()
 foreach($kind in $players){
  $p=New-Blank 'Game.ComponentPlayer';$h=New-ObjectOf 'Game.ComponentHealth';$s=New-ObjectOf 'Game.ComponentSleep';$g=New-Blank 'Game.ComponentGui'
  Set-Property $h 'Health' ([single]$(if($kind-eq'dead'){0}else{1}));Set-Field $s 'm_sleepFactor' ([single]$(if($kind.StartsWith('sleep')){1}else{0}))
  $data=New-Blank 'Game.PlayerData';$widget=New-Blank 'Game.GameWidget';$gui=New-ObjectOf 'Game.CanvasWidget';Set-Property $widget 'GuiWidget' $gui
  Set-Field $data 'm_gameWidget' $widget;Set-Property $p 'PlayerData' $data;Set-Field $g 'm_componentPlayer' $p
  if($kind.Contains('menu')){$d=New-Blank 'Game.GameMenuDialog';Set-Property $d 'ParentWidget' $gui;($game.GetType('Game.DialogsManager').GetField('m_dialogs',$sf).GetValue($null)).Add($d)}
  Set-Property $p 'ComponentHealth' $h;Set-Property $p 'ComponentSleep' $s;Set-Property $p 'ComponentGui' $g;$list.Add($p)
 }
 $sequence=[Collections.Generic.List[object]]::new()
 foreach($frame in @(.033333335,.5,.016666668)){
  $vitalEngineTime.GetProperty('FrameDuration',$sf).SetValue($null,[single]$frame);$clothingClock.NextFrame()
  $sequence.Add([ordered]@{frame=[single]$frame;time=$clothingClock.GameTime;delta=$clothingClock.GameTimeDelta;previous=$clothingClock.PreviousGameTimeDelta;factor=$clothingClock.GameTimeFactor;fixed=$clothingClock.FixedTimeStep;updates=$sleepUpdates.UpdatesPerFrame})
 }
 $timeCases.Add([ordered]@{players=$players;sequence=$sequence})
 ($game.GetType('Game.DialogsManager').GetField('m_dialogs',$sf).GetValue($null)).Clear()
}
$spawnCases=[Collections.Generic.List[object]]::new()
foreach($spec in @(
 @{name='flat-floor';point=@(.5,65.1,.5);boxes=,@(-10,64,-10,10,64,10,2)},
 @{name='blocked-origin';point=@(.5,65.1,.5);boxes=@(@(-10,64,-10,10,64,10,2),@(0,65,0,0,66,0,3))},
 @{name='low-roof';point=@(.5,65.1,.5);boxes=@(@(-10,64,-10,10,64,10,2),@(-1,66,-1,1,66,1,3))},
 @{name='transparent-floor';point=@(.5,65.1,.5);boxes=,@(-10,64,-10,10,64,10,15)},
 @{name='no-ground';point=@(-.2,.5,-.1);boxes=@()},
 @{name='other-spawn';point=@(.5,65.1,.5);other=@(.5,65,.5);boxes=,@(-10,64,-10,10,64,10,2)}
)){
 Setup-Sleep;Setup-Thermal @{boxes=$spec.boxes;temperature=12;humidity=12;rain=0;season=0}
 $data=$clothingPlayer.PlayerData;Set-Field $data 'm_subsystemTerrain' $exSub;Set-Property $data 'SubsystemPlayers' $sleepPlayers
 if($spec.other){$other=New-Blank 'Game.PlayerData';$other.SpawnPosition=Vec3 $spec.other[0] $spec.other[1] $spec.other[2];(Read-Field $sleepPlayers 'm_playersData').Add($other)}
 $point=Vec3 $spec.point[0] $spec.point[1] $spec.point[2]
 $found=$data.GetType().GetMethod('FindNoIntroSpawnPosition',$flags).Invoke($data,@($point,$true))
 $spawnCases.Add([ordered]@{name=$spec.name;point=@($point.X,$point.Y,$point.Z);boxes=$spec.boxes;other=$spec.other;result=@($found.X,$found.Y,$found.Z)})
}
$assets=[ordered]@{};foreach($asset in @('BlocksData.txt','Models/Torch.bin','Models/WoodenLadder.bin','Models/Slab.bin','Models/Stairs.bin')){$assets[$asset]=(Get-FileHash (Join-Path $root "assets/imported/$asset")).Hash.ToLowerInvariant()}
$torch=[Collections.Generic.List[object]]::new()
for($data=0;$data-lt5;$data++){
 $value=31-bor($data-shl14);$boxes=@();foreach($box in $blocks[31].GetCustomCollisionBoxes($exSub,$value)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)}
 $rays=@()
 for($face=0;$face-lt6;$face++){foreach($u in @(.25,.5,.75)){foreach($v in @(.25,.5,.75)){
  $starts=@(@($u,$v,2),@(2,$u,$v),@($u,$v,-1),@(-1,$u,$v),@($u,2,$v),@($u,-1,$v));$dirs=@(@(0,0,-1),@(-1,0,0),@(0,0,1),@(1,0,0),@(0,-1,0),@(0,1,0))
  $p=$starts[$face];$q=$dirs[$face];$ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 $p[0] $p[1] $p[2]),(Vec3 $q[0] $q[1] $q[2])))
  $args=[object[]]@($ray,$exSub,$value,$false,0,[Activator]::CreateInstance($engine.GetType('Engine.BoundingBox')))
  $distance=$blocks[31].GetType().GetMethod('Raycast').Invoke($blocks[31],$args)
  $rays+=,[ordered]@{start=$p;direction=$q;distance=$distance}
 }}}
 $torch.Add([ordered]@{data=$data;boxes=$boxes;rays=$rays})
}
$doc=[ordered]@{format='SLEEP24/1';assemblies=$hashes;assets=$assets;scope='Actual unmodified Sleep.CanSleep/Sleep/WakeUp/Update/Load/Save, VitalStats.UpdateSleep, SubsystemTime.NextFrame policy, PlayerData.FindNoIntroSpawnPosition and Torch.Initialize/GetCustomCollisionBoxes/Raycast, real terrain rays, original Sleep Attacked delegate, RNG/GUI/audio queues, delayed callbacks and stats. Explicit controlled health/wetness/body/input/dialog/clock context and VitalStats-before-Sleep ordering; not original full scheduler, world-file IO, GPU or physical input.';suitability=$suitability;eligibility=$eligibility;traces=$traces;boundaries=$boundaries;time_policy=$timeCases;spawn=$spawnCases;torch=$torch}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,($doc|ConvertTo-Json -Depth 40 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::Optimal);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;eligibility=$eligibility.Count;suitability=$suitability.Count}|ConvertTo-Json))
