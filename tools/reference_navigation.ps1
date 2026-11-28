# Dot-source after original footstep/runtime setup and Initialize-ReferenceItems.
function Nav-Load($component,$values){$args=[object[]]::new(2);$args[0]=$values;$component.GetType().GetMethod('Load',$flags).Invoke($component,$args)|Out-Null}
function Setup-Navigation([string]$name='Cow',[int]$seed=42){
 Setup-Footsteps $seed $false
 $script:navValues=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@($name,$true))
 $script:navPilot=New-ObjectOf 'Game.ComponentPilot';$script:navJump=New-ObjectOf 'Game.ComponentAutoJump';$script:navBodies=New-ObjectOf 'Game.SubsystemBodies'
 $project=Read-Field $exSub 'm_project';$subsystems=Read-Field $project 'm_subsystems';$subsystems.Add($navBodies);Set-Field $navBodies 'm_project' $project
 $script:navInfo=New-Blank 'Game.SubsystemGameInfo';Set-Property $navInfo 'WorldSettings' (New-ObjectOf 'Game.WorldSettings');$navInfo.WorldSettings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),'Survival');$subsystems.Add($navInfo);Set-Field $navInfo 'm_project' $project
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' $navBodies;$subsystems.Add($noise);Set-Field $noise 'm_project' $project
 $components=Read-Field $entity 'm_components';$components.Clear()
 foreach($c in @($body,$footCreature,$footLocomotion,$footSounds,$footHealth,$footModel,$navPilot,$navJump)){$components.Add($c);Set-Field $c 'm_entity' $entity}
 Set-Field $footLocomotion 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]($seed+1))))
 Nav-Load $footLocomotion $navValues['Locomotion']
 Set-Field $navPilot 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 Nav-Load $navPilot ([Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary')))
 if($navValues.ContainsKey('AutoJump')){Nav-Load $navJump $navValues['AutoJump']}
 $moving=New-Blank 'Game.SubsystemMovingBlocks';$f=$moving.GetType().GetField('m_movingBlockSets',$flags);$f.SetValue($moving,[Activator]::CreateInstance($f.FieldType))
 $fluid=New-Blank 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $exSub
 foreach($p in @(@('m_subsystemTerrain',$exSub),@('m_subsystemBodies',$navBodies),@('m_subsystemMovingBlocks',$moving),@('m_subsystemFluidBlockBehavior',$fluid),@('m_subsystemAudio',$exAudio),@('m_subsystemTime',$clock))){Set-Field $body $p[0] $p[1]}
 foreach($key in @('BoxSize','AirDrag','WaterDrag','Mass','Density','MaxSmoothRiseHeight','CanCrouch')){Set-Property $body $key $navValues['Body'][$key]}
 $body.Rotation=$engine.GetType('Engine.Quaternion').GetField('Identity',$sf).GetValue($null);$body.IsSmoothRiseEnabled=$true;$body.IsGravityEnabled=$true
 foreach($chunk in $exTerrain.AllocatedChunks){$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid');for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){$chunk.SetCellValueFast($x,64,$z,3)}}}
 $navBodies.GetType().GetMethod('AddBody',$flags).Invoke($navBodies,@($body))|Out-Null
 $script:navAllBodies=@($body)
 $soundValues=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$soundValues.Add('CustomFootstepSounds',$navValues['CreatureSounds']['CustomFootstepSounds']);Set-Field $footSounds 'm_valuesDictionary' $soundValues
}
function Nav-Destination($point,[single]$speed=.3,[single]$range=1,[bool]$ignore=$false,[bool]$ray=$false,[bool]$risk=$false,$dont=$null){
 $dest=if($null-ne$point){Vec3 $point[0] $point[1] $point[2]}else{$null}
 $navPilot.SetDestination($dest,$speed,$range,$ignore,$ray,$risk,$dont)
}
function Nav-Orders {
 return [ordered]@{walk=$(if($null-ne$footLocomotion.WalkOrder){@($footLocomotion.WalkOrder.X,$footLocomotion.WalkOrder.Y)}else{$null});fly=$(if($null-ne$footLocomotion.FlyOrder){V $footLocomotion.FlyOrder}else{$null});swim=$(if($null-ne$footLocomotion.SwimOrder){V $footLocomotion.SwimOrder}else{$null});turn=@($footLocomotion.TurnOrder.X,$footLocomotion.TurnOrder.Y);jump=$footLocomotion.JumpOrder}
}
function Nav-PilotState {
 $near=@();foreach($b in (Read-Field $navPilot 'm_nearbyBodies')){for($i=0;$i-lt$navAllBodies.Count;$i++){if([object]::ReferenceEquals($b,$navAllBodies[$i])){$near+=,$i}}}
 return [ordered]@{destination=$(if($null-ne$navPilot.Destination){V $navPilot.Destination}else{$null});stuck=$navPilot.IsStuck;next=(Read-Field $navPilot 'm_nextUpdateTime');last_check=(Read-Field $navPilot 'm_lastStuckCheckTime');count=(Read-Field $navPilot 'm_stuckCount');above=(Read-Field $navPilot 'm_aboveBelowTime');last_position=$(if($null-ne(Read-Field $navPilot 'm_lastStuckCheckPosition')){V (Read-Field $navPilot 'm_lastStuckCheckPosition')}else{$null});bodies_next=(Read-Field $navPilot 'm_nextBodiesUpdateTime');near=$near;random=(Read-Field $navPilot 'm_random').State;smooth=$body.IsSmoothRiseEnabled}
}
function Nav-ClearOrders {$footLocomotion.WalkOrder=$null;$footLocomotion.FlyOrder=$null;$footLocomotion.SwimOrder=$null;$footLocomotion.TurnOrder=Vec2 0 0;$footLocomotion.JumpOrder=[single]0}

function Ordered-NavCase($case){$result=[ordered]@{};foreach($key in ($case.Keys|Sort-Object)){$result[$key]=$case[$key]};return $result}
