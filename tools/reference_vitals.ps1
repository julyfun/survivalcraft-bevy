# CPU dependencies for unmodified ComponentVitalStats temperature/wetness methods.
function Setup-Vitals($scene,[string]$mode='Survival',[single]$initialTemperature=12,[single]$initialWetness=0){
 Setup-ClothingDynamics $mode 30
 Setup-Thermal $scene
 $script:vitals=$clothingVitals
 foreach($pair in @(@('m_componentPlayer',$clothingPlayer),@('m_subsystemTime',$clothingClock),@('m_subsystemGameInfo',$clothingInfo),@('m_subsystemWeather',$weather),@('m_subsystemMetersBlockBehavior',$meters),@('m_subsystemAudio',$exAudio))){Set-Field $vitals $pair[0] $pair[1]}
 Set-Property $clothingPlayer 'ComponentVitalStats' $vitals
 $settings=$clothingInfo.WorldSettings;$settings.AreAdventureSurvivalMechanicsEnabled=$true
 Set-Property $vitals 'Temperature' $initialTemperature;Set-Property $vitals 'Wetness' $initialWetness
 Set-Field $vitals 'm_lastTemperature' $initialTemperature;Set-Field $vitals 'm_lastWetness' $initialWetness
 Set-Field $vitals 'm_targetTemperature' $initialTemperature;Set-Field $vitals 'm_environmentTemperature' ([single]8)
 $script:vitalHealth=New-ObjectOf 'Game.ComponentHealth';Set-Property $vitalHealth 'Health' ([single]1)
 # Injury uses the real method, with a non-player creature dependency (no unrelated player-stat persistence).
 $creature=New-Blank 'Game.ComponentCreature';Set-Property $creature 'ComponentBody' $clothingBody
 Set-Field $vitalHealth 'm_componentCreature' $creature;Set-Property $clothingPlayer 'ComponentHealth' $vitalHealth
 $script:vitalOverlays=New-Blank 'Game.ComponentScreenOverlays';Set-Property $clothingPlayer 'ComponentScreenOverlays' $vitalOverlays
 $script:vitalSounds=New-ObjectOf 'Game.ComponentCreatureSounds'
 foreach($pair in @(@('m_subsystemTime',$clothingClock),@('m_subsystemAudio',$exAudio),@('m_componentCreature',$creature),@('m_moanSound','Audio/Creatures/MaleMoan'),@('m_moanSoundMinDistance',[single]4))){Set-Field $vitalSounds $pair[0] $pair[1]}
 Set-Field $vitalSounds 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 Set-Property $clothingPlayer 'ComponentCreatureSounds' $vitalSounds
 $script:vitalBar=New-ObjectOf 'Game.ValueBarWidget';Set-Property $clothingGui 'TemperatureBarWidget' $vitalBar
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$texture=Read-Field $clothing 'm_skinTexture';$script:vitalSubtextures=@()
 $atlas=$game.GetType('Game.TextureAtlasManager').GetField('m_subtextures',$sf).GetValue($null)
 foreach($i in 0..6){$sub=[Activator]::CreateInstance($game.GetType('Game.Subtexture'),@($texture,(Vec2 0 0),(Vec2 1 1)));$script:vitalSubtextures+=,$sub;$atlas["Textures/Atlas/Temperature$i"]=$sub}
 $script:vitalEngineTime=$engine.GetType('Engine.Time');$script:vitalPending=$vitalEngineTime.GetField('m_delayedExecutionsRequests',$sf).GetValue($null);$vitalPending.Clear()
 $vitalEngineTime.GetProperty('FrameStartTime',$sf).SetValue($null,[double]0)
}
function Set-VitalTime([double]$time,[single]$dt){
 Set-Field $clothingClock 'm_gameTime' $time;Set-Field $clothingClock 'm_gameTimeDelta' $dt
 $vitalEngineTime.GetProperty('FrameStartTime',$sf).SetValue($null,$time)
 # Execute the original queued delegate at the deterministic fixture clock. The
 # queue ordering/removal mirrors Engine.Time.BeforeFrame; no method is patched.
 $i=0;while($i-lt$vitalPending.Count){$request=$vitalPending[$i];if($request.Time-ge0-and$time-ge$request.Time){$vitalPending.RemoveAt($i);$request.Action.Invoke()}else{$i++}}
}
function Vital-Snapshot{
 $messages=@();foreach($m in (Read-Field $clothingMessages 'm_messages')){$messages+=,[ordered]@{text=$m.LabelWidget.Text;blinking=$m.Blinking}}
 $queue=@();foreach($r in $vitalPending){$queue+=,$r.Time}
 $bar=-1;for($i=0;$i-lt$vitalSubtextures.Count;$i++){if($vitalBar.BarSubtexture-eq$vitalSubtextures[$i]){$bar=$i}}
 return [ordered]@{temperature=$vitals.Temperature;wetness=$vitals.Wetness;last_temperature=(Read-Field $vitals 'm_lastTemperature');last_wetness=(Read-Field $vitals 'm_lastWetness');target=(Read-Field $vitals 'm_targetTemperature');flux=(Read-Field $vitals 'm_targetTemperatureFlux');environment=$vitals.EnvironmentTemperature;blackout_duration=(Read-Field $vitals 'm_temperatureBlackoutDuration');blackout=(Read-Field $vitals 'm_temperatureBlackoutFactor');ice=$vitalOverlays.IceFactor;health=$vitalHealth.Health;cause=$vitalHealth.CauseOfDeath;bar=$bar;flash=(Read-Field $vitalBar 'm_flashCount');messages=$messages;pending=$queue;moan_time=(Read-Field $vitalSounds 'm_lastSoundTime');moan_random=(Read-Field $vitalSounds 'm_random').State}
}
