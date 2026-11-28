# Dot-source after reference_navigation and original runtime/content setup.
function Setup-Behavior([string]$name='Cow',[int]$seed=42){
 Setup-Navigation $name $seed
 $script:behaviorWalk=New-ObjectOf 'Game.ComponentWalkAroundBehavior';$script:behaviorLook=New-ObjectOf 'Game.ComponentLookAroundBehavior'
 $script:behaviorPath=New-ObjectOf 'Game.ComponentPathfinding';$script:behaviorSelector=New-ObjectOf 'Game.ComponentBehaviorSelector'
 $project=Read-Field $exSub 'm_project';$subs=Read-Field $project 'm_subsystems'
 foreach($sub in @($materialAudio,(New-ObjectOf 'Game.SubsystemPathfinding'))){$subs.Add($sub);Set-Field $sub 'm_project' $project}
 $components=Read-Field $entity 'm_components';foreach($c in @($behaviorWalk,$behaviorLook,$behaviorPath,$behaviorSelector)){$components.Add($c);Set-Field $c 'm_entity' $entity}
 $script:behaviorModel=New-ObjectOf 'Game.ComponentFourLeggedModel';Set-Property $footCreature 'ComponentCreatureModel' $behaviorModel
 Set-Field $behaviorModel 'm_componentCreature' $footCreature;Set-Field $behaviorModel 'm_subsystemTime' $clock
 $script:baseModelType=$game.GetType('Game.ComponentCreatureModel')
 $baseModelType.GetField('m_random',$flags).SetValue($behaviorModel,([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]($seed+3)))))
 foreach($pair in @(@($behaviorWalk,$seed),@($behaviorLook,($seed+1)),@($behaviorPath,($seed+2)),@($footSounds,($seed+4)))){Set-Field $pair[0] 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$pair[1])))}
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]($seed+5))))
 Nav-Load $footSounds $navValues['CreatureSounds']
 $empty=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'))
 Nav-Load $behaviorPath $empty;Nav-Load $behaviorWalk $empty;Nav-Load $behaviorLook $empty;Nav-Load $behaviorSelector $empty
 foreach($chunk in $exTerrain.AllocatedChunks){for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){$chunk.SetTopHeightFast($x,$z,64)}}}
}
function Behavior-State {
 return [ordered]@{walk=[ordered]@{active=$behaviorWalk.IsActive;state=(Read-Field $behaviorWalk 'm_stateMachine').CurrentState;importance=$behaviorWalk.ImportanceLevel;random=(Read-Field $behaviorWalk 'm_random').State};look=[ordered]@{active=$behaviorLook.IsActive;state=(Read-Field $behaviorLook 'm_stateMachine').CurrentState;importance=$behaviorLook.ImportanceLevel;remaining=(Read-Field $behaviorLook 'm_lookAroundTime');random=(Read-Field $behaviorLook 'm_random').State};path=[ordered]@{state=(Read-Field $behaviorPath 'm_stateMachine').CurrentState;destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;stuck=$behaviorPath.IsStuck;changed=(Read-Field $behaviorPath 'm_destinationChanged');next=(Read-Field $behaviorPath 'm_nextUpdateTime');congestion=(Read-Field $behaviorPath 'm_pathfindingCongestion');random=(Read-Field $behaviorPath 'm_random').State};random_look=(V ($baseModelType.GetField('m_randomLookPoint',$flags).GetValue($behaviorModel)));model_random=($baseModelType.GetField('m_random',$flags).GetValue($behaviorModel)).State;sound_random=(Read-Field $footSounds 'm_random').State;last_sound=(Read-Field $footSounds 'm_lastSoundTime');clip_random=(Read-Field $exAudio 'm_random').State}
}
function Behavior-FrameClock([double]$time,[single]$dt,[int]$tick){
 Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt
 $et=$engine.GetType('Engine.Time');$et.GetField('<FrameStartTime>k__BackingField',$sf).SetValue($null,$time);$et.GetField('<FrameDuration>k__BackingField',$sf).SetValue($null,$dt);$et.GetField('<PreviousFrameStartTime>k__BackingField',$sf).SetValue($null,($time-[double]$dt));$et.GetField('<FrameIndex>k__BackingField',$sf).SetValue($null,$tick)
}
