# Source component calls. No source method is patched or replaced.
function Setup-Chase($case){
 Setup-Behavior $case.template $case.seed
 if($case.fixed){Set-Property $clock 'FixedTimeStep' ([Nullable[single]][single](1./30.))}
 $script:chase=New-ObjectOf 'Game.ComponentChaseBehavior';$script:chaseMiner=New-ObjectOf 'Game.ComponentMiner'
 (Read-Field $entity 'm_components').Remove($footModel)|Out-Null;(Read-Field $entity 'm_components').Add($behaviorModel);Set-Field $behaviorModel 'm_entity' $entity
 $project=Read-Field $exSub 'm_project';$script:chaseSky=New-Blank 'Game.SubsystemSky';$script:chasePlayers=New-ObjectOf 'Game.SubsystemPlayers'
 foreach($s in @($chaseSky,$chasePlayers)){(Read-Field $project 'm_subsystems').Add($s);Set-Field $s 'm_project' $project}
 Set-Property $chaseSky 'SkyLightIntensity' ([single]$case.sky)
 foreach($c in @($chase,$chaseMiner)){(Read-Field $entity 'm_components').Add($c);Set-Field $c 'm_entity' $entity}
 Set-Field $entity 'm_isAddedToProject' $true
 Set-Property $footCreature 'Category' $navValues['Creature']['Category'];Set-Property $footCreature 'DisplayName' $navValues['Creature']['DisplayName'];Set-Field $footCreature 'm_killVerbs' ([string[]]([string]$navValues['Creature']['KillVerbs']).Split(','))
 Set-Field $footHealth 'm_componentCreature' $footCreature
 Set-Property $chaseMiner 'ComponentCreature' $footCreature;Set-Property $chaseMiner 'AttackPower' ([single]$navValues['Miner']['AttackPower']);Set-Property $chaseMiner 'AutoInteractRate' ([single]$navValues['Miner']['AutoInteractRate'])
 foreach($p in @(@('m_subsystemTime',$clock),@('m_subsystemGameInfo',$navInfo),@('m_subsystemTerrain',$exSub),@('m_subsystemAudio',$exAudio),@('m_subsystemBodies',$navBodies),@('m_subsystemMovingBlocks',(New-ObjectOf 'Game.SubsystemMovingBlocks')))){Set-Field $chaseMiner $p[0] $p[1]}
 Set-Field $chaseMiner 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@(77)))
 $script:chaseGlobal=$chaseMiner.GetType().GetField('s_random',$sf).GetValue($null);$chaseGlobal.State=([Activator]::CreateInstance($game.GetType('Game.Random'),@(100))).State
 Set-Field $chase 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$case.seed)))
 $script:chaseTarget=New-Blank 'Game.ComponentPlayer';$script:chaseTargetBody=New-ObjectOf 'Game.ComponentBody';$script:chaseTargetHealth=New-Blank 'Game.ComponentHealth';$script:chaseTargetMotion=New-ObjectOf 'Game.ComponentLocomotion';$script:chaseTargetModel=New-ObjectOf 'Game.ComponentHumanModel'
 $script:chaseTargetEntity=Combat-Entity $project @($chaseTarget,$chaseTargetBody,$chaseTargetHealth,$chaseTargetMotion,$chaseTargetModel)
 Set-Field $chaseTargetEntity 'm_isAddedToProject' $true
 $pv=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@('Player',$true))
 Set-Property $chaseTargetBody 'BoxSize' $pv['Body']['BoxSize'];Set-Property $chaseTargetBody 'Mass' ([single]$pv['Body']['Mass']);$chaseTargetBody.Position=Vec3 $case.target[0] $case.target[1] $case.target[2]
 Set-Property $chaseTarget 'ComponentBody' $chaseTargetBody;Set-Property $chaseTarget 'ComponentHealth' $chaseTargetHealth;Set-Property $chaseTarget 'ComponentLocomotion' $chaseTargetMotion;Set-Property $chaseTarget 'ComponentCreatureModel' $chaseTargetModel;Set-Property $chaseTarget 'Category' $pv['Player']['Category']
 Set-Field $chaseTargetModel 'm_componentCreature' $chaseTarget
 Set-Property $chaseTargetHealth 'Health' ([single]1);Set-Property $chaseTargetHealth 'AttackResilience' ([single]$pv['Health']['AttackResilience']);Set-Property $chaseTargetHealth 'IsInvulnerable' ($case.mode-eq0);Set-Field $chaseTargetHealth 'm_componentCreature' $chaseTarget;Set-Field $chaseTargetHealth 'm_componentPlayer' $chaseTarget
 $stats=New-ObjectOf 'Game.SubsystemPlayerStats';Set-Field $chaseTarget 'm_subsystemPlayerStats' $stats;$pd=New-Blank 'Game.PlayerData';$pd.Level=[single]1;Set-Property $chaseTarget 'PlayerData' $pd
 $day=New-Blank 'Game.SubsystemTimeOfDay';Set-Field $day 'm_subsystemGameInfo' $navInfo;Set-Field $chaseTargetHealth 'm_subsystemTimeOfDay' $day
 (Read-Field $chasePlayers 'm_componentPlayers').Add($chaseTarget)
 $navBodies.GetType().GetMethod('AddBody',$flags).Invoke($navBodies,@($chaseTargetBody))|Out-Null
 $navInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),[int]$case.mode)
 Nav-Load $chase $navValues['ChaseBehavior']
 $selected=Read-Field $behaviorSelector 'm_behaviors';$selected.Clear();$selected.Add($chase)
 $script:navAllBodies=@($body,$chaseTargetBody)
}
function Chase-Snapshot {
 return [ordered]@{state=(Read-Field $chase 'm_stateMachine').CurrentState;active=$chase.IsActive;importance=$chase.ImportanceLevel;target=($null-ne$chase.Target);range=(Read-Field $chase 'm_range');chase_time=(Read-Field $chase 'm_chaseTime');persistent=(Read-Field $chase 'm_isPersistent');suppression=(Read-Field $chase 'm_autoChaseSuppressionTime');in_range=(Read-Field $chase 'm_targetInRangeTime');unsuitable=(Read-Field $chase 'm_targetUnsuitableTime');dt=(Read-Field $chase 'm_dt');next=(Read-Field $chase 'm_nextUpdateTime');random=(Read-Field $chase 'm_random').State;destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;path_range=$behaviorPath.Range;max_positions=$behaviorPath.MaxPathfindingPositions;random_movements=$behaviorPath.UseRandomMovements;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;dont=($null-ne$behaviorPath.DoNotAvoidBody);changed=(Read-Field $behaviorPath 'm_destinationChanged');path_next=(Read-Field $behaviorPath 'm_nextUpdateTime');miner_random=(Read-Field $chaseMiner 'm_random').State;miner_last=(Read-Field $chaseMiner 'm_lastHitTime');global_random=$chaseGlobal.State;target_health=$chaseTargetHealth.Health;cause=$chaseTargetHealth.CauseOfDeath;impulse=(V (Read-Field $chaseTargetBody 'm_totalImpulse'));stun=$chaseTargetMotion.StunTime;sound_random=(Read-Field $footSounds 'm_random').State;last_sound=(Read-Field $footSounds 'm_lastSoundTime');clip_random=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)}
}
