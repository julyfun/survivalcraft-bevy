# Original objects with declared initial state; no original method is patched.
function Combat-Entity($project,$components){
 $e=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$f=$e.GetType().GetField('m_components',$flags);$f.SetValue($e,[Activator]::CreateInstance($f.FieldType));Set-Field $e 'm_project' $project
 foreach($c in $components){(Read-Field $e 'm_components').Add($c);Set-Field $c 'm_entity' $e};return ,$e
}
function Setup-Combat($case){
 $script:combatMessages=$null
 $game.GetType('Game.SettingsManager').GetProperty('CreativeDigTime',$sf).SetValue($null,[single]0.2)
 Setup-Navigation 'Cow' 42
 $script:combatProject=Read-Field $exSub 'm_project';$stats=New-ObjectOf 'Game.SubsystemPlayerStats';(Read-Field $combatProject 'm_subsystems').Add($stats);Set-Field $stats 'm_project' $combatProject
 $script:combatParticles=@((Read-Field $combatProject 'm_subsystems')|Where-Object{$_.GetType().FullName-eq'Game.SubsystemParticles'})[0]
 $script:combatPicks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $combatPicks 'm_subsystemGameInfo' $navInfo
 $script:combatHealth=$footHealth;Set-Field $combatHealth 'm_componentCreature' $footCreature;Set-Field $combatHealth 'm_subsystemPickables' $combatPicks;Set-Field $combatHealth 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@(77)))
 Set-Property $combatHealth 'Health' ([single]1);Set-Property $combatHealth 'AttackResilience' ([single]35);Set-Property $combatHealth 'IsInvulnerable' ([bool]$case.invulnerable)
 Set-Property $footCreature 'Category' ([Enum]::ToObject($game.GetType('Game.CreatureCategory'),2));Set-Field $entity 'm_project' $combatProject
 $script:combatAttacker=New-Blank $(if($case.npc){'Game.ComponentCreature'}else{'Game.ComponentPlayer'})
 $script:combatBody=New-ObjectOf 'Game.ComponentBody';$combatBody.Position=Vec3 .5 65 2.5;Set-Property $combatBody 'Mass' ([single]75);Set-Property $combatBody 'BoxSize' (Vec3 .6 1.77 .6)
 Set-Property $combatAttacker 'ComponentBody' $combatBody;Set-Property $combatAttacker 'DisplayName' 'Player';Set-Field $combatAttacker 'm_killVerbs' ([string[]]@('killed'));Set-Field $combatAttacker 'm_subsystemPlayerStats' $stats
 $script:combatMiner=New-ObjectOf 'Game.ComponentMiner';Set-Property $combatMiner 'ComponentCreature' $combatAttacker
 $script:combatInventory=New-ObjectOf 'Game.ComponentInventory';$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic);$slots=Read-Field $combatInventory 'm_slots';for($i=0;$i-lt26;$i++){$slots.Add([Activator]::CreateInstance($slotType))}
 $script:combatAttackerEntity=Combat-Entity $combatProject @($combatAttacker,$combatBody,$combatMiner,$combatInventory)
 Set-Property $combatMiner 'Inventory' $combatInventory
 if(!$case.npc){
  $pd=New-Blank 'Game.PlayerData';$pd.Level=[single]$(if($case.ContainsKey('level')){$case.level}else{100});Set-Property $combatAttacker 'PlayerData' $pd
  $level=New-Blank 'Game.ComponentLevel';Set-Property $level 'StrengthFactor' ([single]$(if($case.ContainsKey('strength')){$case.strength}else{1}));Set-Property $combatAttacker 'ComponentLevel' $level
  Set-Property $combatMiner 'ComponentPlayer' $combatAttacker
  $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$font=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Media.BitmapFont'))
  foreach($name in @('Fonts/Pericles24','Fonts/Pericles32')){$cache.Invoke($null,@($name,$font))|Out-Null}
  $cache.Invoke($null,@('Widgets/MessageWidget',[System.Xml.Linq.XElement]::Parse([IO.File]::ReadAllText((Join-Path $root 'assets/imported/Widgets/MessageWidget.xml')))))|Out-Null
  $script:combatMessages=New-ObjectOf 'Game.MessageWidget';$gui=New-Blank 'Game.ComponentGui';Set-Field $gui 'm_messageWidget' $combatMessages;Set-Field $gui 'm_subsystemAudio' $exAudio;Set-Property $combatAttacker 'ComponentGui' $gui
  Set-Field $gui 'm_entity' $combatAttackerEntity;(Read-Field $combatAttackerEntity 'm_components').Add($gui)
 }
 foreach($p in @(@('m_subsystemTime',$clock),@('m_subsystemGameInfo',$navInfo),@('m_subsystemTerrain',$exSub),@('m_subsystemAudio',$exAudio))){Set-Field $combatMiner $p[0] $p[1]}
 Set-Property $combatMiner 'AttackPower' ([single]$(if($case.ContainsKey('power')){$case.power}else{1}))
 Set-Field $combatMiner 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@(42)))
 $script:combatGlobal=$combatMiner.GetType().GetField('s_random',$sf).GetValue($null);$combatGlobal.State=([Activator]::CreateInstance($game.GetType('Game.Random'),@(100))).State
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@(11)))
 $navInfo.WorldSettings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),$(if($case.creative){'Creative'}else{'Challenging'}));$navInfo.WorldSettings.IsFriendlyFireEnabled=!$case.friendly_disabled
 if($case.friendly_disabled){$marker=New-Blank 'Game.ComponentPlayer';Set-Field $marker 'm_entity' $entity;(Read-Field $entity 'm_components').Add($marker)}
 if($case.tool){$combatInventory.AddSlotItems(0,[int]$case.tool,1)}
}
function Combat-Snapshot {
 $texts=@();foreach($pool in (Read-Field $combatParticles 'm_particleSystems').Keys){if($pool.GetType().Name-eq'HitValueParticleSystem'){$p=(Read-Field $pool 'm_particles')[0];$texts+=,[ordered]@{text=$p.Text;position=(V $p.Position);velocity=(V $p.Velocity);ttl=$p.TimeToLive}}}
 $stats=if($combatAttacker.PlayerStats){[ordered]@{attempts=$combatAttacker.PlayerStats.MeleeAttacks;hits=$combatAttacker.PlayerStats.MeleeHits;kills=$combatAttacker.PlayerStats.LandCreatureKills}}else{$null}
 $messages=if($combatMessages){@((Read-Field $combatMessages 'm_messages')|ForEach-Object{$_.LabelWidget.Text})}else{@()}
 $xp=@($combatPicks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=(V $_.Position);velocity=(V $_.Velocity)}})
 return [ordered]@{health=$combatHealth.Health;cause=$combatHealth.CauseOfDeath;impulse=(V (Read-Field $body 'm_totalImpulse'));stun=$footLocomotion.StunTime;last=(Read-Field $combatMiner 'm_lastHitTime');phase=$combatMiner.PokingPhase;random=(Read-Field $combatMiner 'm_random').State;global_random=$combatGlobal.State;health_random=(Read-Field $combatHealth 'm_random').State;clips=(Read-Field $exAudio 'm_random').State;tool=$combatInventory.GetSlotValue(0);count=$combatInventory.GetSlotCount(0);texts=$texts;stats=$stats;experience=$xp;messages=$messages;sounds=(Queued-Sounds)}
}
