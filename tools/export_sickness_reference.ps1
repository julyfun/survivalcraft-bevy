[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/sickness-reference-work'),[switch]$SetupOnly)
$sicknessSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_metabolism_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Setup-Sickness([string]$mode='Survival',[single]$health=1,[single]$duration=0){
 Setup-Metabolism $mode 0.1 1
 Set-Field $clothingPlayer 'm_subsystemPlayerStats' (New-ObjectOf 'Game.SubsystemPlayerStats')
 foreach($pair in @(@('m_componentPlayer',$clothingPlayer),@('m_subsystemTime',$clothingClock),@('m_subsystemGameInfo',$clothingInfo),@('m_subsystemTerrain',$exSub),@('m_subsystemParticles',$clothingParticles))){Set-Field $metaSick $pair[0] $pair[1]}
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $exSub.Project;Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType));Set-Field $metaSick 'm_entity' $entity
 (Read-Field $entity 'm_components').Add($clothingPlayer);Set-Field $clothingPlayer 'm_entity' $entity
 $subs=Read-Field $exSub.Project 'm_subsystems'
 foreach($sub in @($clothingInfo,$clothingClock,$clothingParticles,$exSub)){if(!$subs.Contains($sub)){$subs.Add($sub)};Set-Field $sub 'm_project' $exSub.Project}
 $noise=Read-Field $ex 'm_subsystemNoise';(Read-Field $exSub.Project 'm_subsystems').Add($noise);Set-Field $noise 'm_project' $exSub.Project
 Set-Field $metaSick 'm_sicknessDuration' $duration;Set-Property $vitalHealth 'Health' $health
 Set-Field $vitalSounds 'm_pukeSound' 'Audio/Creatures/MalePuke';Set-Field $vitalSounds 'm_pukeSoundMinDistance' ([single]4)
 $texture=Read-Field $clothing 'm_skinTexture';$name=$game.ManifestModule.ResolveString(0x70014cf3)
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@($name,$texture))|Out-Null
 Set-Field $metaModel 'm_eyeRotation' ($engine.GetType('Engine.Quaternion').GetField('Identity',$sf).GetValue($null))
 $queueField=$clothingClock.GetType().GetField('m_delayedExecutionsRequests',$flags)
 $script:sickQueue=[Activator]::CreateInstance($queueField.FieldType);$queueField.SetValue($clothingClock,$sickQueue)
 $script:sickPukes=[Collections.Generic.List[object]]::new()
}
function Set-SicknessTime([double]$time,[single]$dt,[double]$clock){
 Set-Field $clothingClock 'm_gameTime' $time;Set-Field $clothingClock 'm_gameTimeDelta' $dt
 $vitalEngineTime.GetProperty('FrameStartTime',$sf).SetValue($null,$clock)
 $i=0;while($i-lt$sickQueue.Count){$r=$sickQueue[$i];if($time-ge$r.GameTime){$sickQueue.RemoveAt($i);$r.Action.Invoke()}else{$i++}}
}
function Sickness-Snapshot {
 $puke=Read-Field $metaSick 'm_pukeParticleSystem'
 $messages=@((Read-Field $clothingMessages 'm_messages')|ForEach-Object{[ordered]@{text=$_.LabelWidget.Text;blinking=$_.Blinking}})
 $queue=@($sickQueue|ForEach-Object{[ordered]@{at=$_.GameTime;method=$_.Action.Method.Name}})
 return [ordered]@{duration=(Read-Field $metaSick 'm_sicknessDuration');greenout_duration=(Read-Field $metaSick 'm_greenoutDuration');greenout=(Read-Field $metaSick 'm_greenoutFactor');overlay=$vitalOverlays.GreenoutFactor;last_nausea=(Read-Field $metaSick 'm_lastNauseaTime');last_puke=(Read-Field $metaSick 'm_lastPukeTime');last_message=(Read-Field $metaSick 'm_lastMessageTime');puking=$metaSick.IsPuking;puke=$(if($puke){[ordered]@{duration=(Read-Field $puke 'm_duration');stopped=$puke.IsStopped}}else{$null});health=$vitalHealth.Health;cause=$vitalHealth.CauseOfDeath;look=@($clothingLocomotion.LookOrder.X,$clothingLocomotion.LookOrder.Y);times_sick=$clothingPlayer.PlayerStats.TimesWasSick;times_puked=$clothingPlayer.PlayerStats.TimesPuked;moan_time=(Read-Field $vitalSounds 'm_lastSoundTime');puke_sound_time=(Read-Field $vitalSounds 'm_lastPukeSoundTime');sound_random=(Read-Field $vitalSounds 'm_random').State;messages=$messages;queue=$queue}
}
if($sicknessSetupOnly){return}
$cases=@(
 @{name='new-disease';frames=360;start=$true},@{name='periodic-and-cooldowns';frames=2400;duration=900},
 @{name='short-recovery';frames=30;duration=0.2},@{name='creative';frames=60;duration=900;mode='Creative'},
 @{name='harmless';frames=360;duration=900;mode='Harmless'},@{name='mechanics-off';frames=60;duration=900;off=$true},
 @{name='sleeping';frames=720;duration=900;sleep=$true},@{name='dead';frames=720;duration=900;health=0},
 @{name='low-health';frames=720;duration=900;health=0.08},@{name='low-floor';frames=720;duration=900;health=0.05},
 @{name='large-step-expiration';frames=905;duration=900;dt=1},@{name='repeated-start';frames=90;duration=123;start=$true},
 @{name='puke-cooldown-boundaries';frames=1800;duration=900;nausea=@(1,2,1501,1502)},
 @{name='queued-injury-snapshot';frames=60;duration=900;health=0.08;nausea=@(1,2,3,4)},
 @{name='puke-pitch';frames=240;duration=900;pitch=1.2},@{name='mode-switch';frames=360;duration=900;switch=$true}
)
$traces=[Collections.Generic.List[object]]::new()
foreach($case in $cases){
 $mode=if($case.mode){$case.mode}else{'Survival'};$health=[single]$(if($case.ContainsKey('health')){$case.health}else{1});$duration=[single]$case.duration;$dt=[single]$(if($case.dt){$case.dt}else{1./30.})
 Setup-Sickness $mode $health $duration
 if($case.start){$metaSick.StartSickness()};if($case.off){$clothingInfo.WorldSettings.AreAdventureSurvivalMechanicsEnabled=$false}
 Set-Field $metaSleep 'm_sleepStartTime' $(if($case.sleep){[Nullable[double]]0}else{$null})
 $initial=Sickness-Snapshot;$frames=[Collections.Generic.List[object]]::new();$time=[double]0
 for($i=1;$i-le$case.frames;$i++){
  (Read-Field $clothingMessages 'm_messages').Clear();$clothingMessages.Children.Clear();(Read-Field $exAudio 'm_queuedSounds').Clear()
  $time+=[double]$dt;Set-SicknessTime $time $dt $time
  if($case.switch-and$i-eq120){$clothingInfo.WorldSettings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),'Creative')}
  if($case.switch-and$i-eq240){$clothingInfo.WorldSettings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),'Survival')}
  $clothingLocomotion.LookOrder=Vec2 0 0;Set-Property $clothingLocomotion 'LookAngles' (Vec2 0 ([single]$case.pitch));$vitalOverlays.GreenoutFactor=[single]0
  $nausea=$case.nausea-and$case.nausea.Contains($i);if($nausea){$metaSick.NauseaEffect()}
  $metaSick.Update($dt)
  $puke=Read-Field $metaSick 'm_pukeParticleSystem';if($puke-and!$sickPukes.Contains($puke)){$sickPukes.Add($puke)}
  # Execute actual particle methods for their real stopped state. Geometry,
  # object-hash emission noise and particle RNG are outside this scalar fixture.
  foreach($system in $sickPukes){$null=$system.Simulate($dt)}
  $frames.Add([ordered]@{time=$time;clock=$time;mode=[int]$clothingInfo.WorldSettings.GameMode;mechanics=$clothingInfo.WorldSettings.AreAdventureSurvivalMechanicsEnabled;dt=$dt;pitch=[single]$case.pitch;nausea=[bool]$nausea;after=(Sickness-Snapshot)})
 }
 $saved=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$metaSick.GetType().GetMethod('Save',$flags).Invoke($metaSick,@($saved,$null))|Out-Null
 $loaded=New-ObjectOf 'Game.ComponentSickness';Set-Field $loaded 'm_entity' (Read-Field $metaSick 'm_entity');$loaded.GetType().GetMethod('Load',$flags).Invoke($loaded,@($saved,$null))|Out-Null
 $savedKeys=@($saved.Keys|Sort-Object)
 $restored=[ordered]@{keys=$savedKeys;saved_duration=$saved['SicknessDuration'];duration=(Read-Field $loaded 'm_sicknessDuration');last_nausea=(Read-Field $loaded 'm_lastNauseaTime');last_puke=(Read-Field $loaded 'm_lastPukeTime');last_message=(Read-Field $loaded 'm_lastMessageTime');greenout=(Read-Field $loaded 'm_greenoutFactor');greenout_duration=(Read-Field $loaded 'm_greenoutDuration');puking=$loaded.IsPuking}
 $traces.Add([ordered]@{name=$case.name;health=$health;duration=$duration;start=[bool]$case.start;sleeping=[bool]$case.sleep;initial=$initial;frames=$frames;component_save_load=$restored})
 Write-Host "Executed original sickness $($case.name): $($frames.Count) frames"
}
$look=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('MalePlayer',$true))['Locomotion']['LookSpeed']
$doc=[ordered]@{format='SICKNESS24/1';assemblies=$hashes;scope='Unmodified Sickness.Update, NauseaEffect, StartSickness, component Save/Load, real delayed delegates/health/GUI/stats/moan/puke sound state and actual PukeParticleSystem.Simulate stopped state. Controlled body/eye/pitch/sleep context, Update then explicit source particle simulation; excludes original full scheduler, rendered particles/object-hash emission and device audio. Component Load reuses the probe project; full world load replaces its subsystem queues separately.';notice=$game.ManifestModule.ResolveString(0x700025e5);injury_cause=$game.ManifestModule.ResolveString(0x70001da3);eat_sound=$game.ManifestModule.ResolveString(0x70002907);player_look_speed=$look;traces=$traces}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),($doc|ConvertTo-Json -Depth 40 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
Write-Host "Exported actual sickness traces=$($traces.Count)"
