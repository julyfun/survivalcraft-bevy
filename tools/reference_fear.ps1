# Dot-source after reference_behavior. Original methods remain unmodified.
function Setup-Fear([int]$seed=42){
 Setup-Behavior 'Cow' $seed
 $script:fear=New-ObjectOf 'Game.ComponentRunAwayBehavior'
 (Read-Field $entity 'm_components').Add($fear);Set-Field $fear 'm_entity' $entity
 Set-Field $fear 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 Nav-Load $fear ([Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary')))
 $script:fearAttacker=New-ObjectOf 'Game.ComponentBody';$script:fearAttackerHealth=New-Blank 'Game.ComponentHealth'
 $project=Read-Field $exSub 'm_project';$script:fearAttackerEntity=Combat-Entity $project @($fearAttacker,$fearAttackerHealth)
 Set-Field $fearAttackerEntity 'm_isAddedToProject' $true;Set-Property $fearAttackerHealth 'Health' ([single]1)
 $fearAttacker.Position=Vec3 .5 65 2.5
}
function Fear-State {
 return [ordered]@{state=(Read-Field $fear 'm_stateMachine').CurrentState;importance=$fear.ImportanceLevel;attacker=($null-ne(Read-Field $fear 'm_attacker'));forget=(Read-Field $fear 'm_timeToForgetAttacker');noise=(Read-Field $fear 'm_heardNoise');noise_position=$(if($null-ne(Read-Field $fear 'm_lastNoiseSourcePosition')){V (Read-Field $fear 'm_lastNoiseSourcePosition')}else{$null});random=(Read-Field $fear 'm_random').State;destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;sound_random=(Read-Field $footSounds 'm_random').State;last_sound=(Read-Field $footSounds 'm_lastSoundTime');clip_random=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)}
}
