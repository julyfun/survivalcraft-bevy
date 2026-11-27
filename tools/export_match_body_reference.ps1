[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/onfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_on_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('CreativeReach',$sf).SetValue($null,[single]7.5)
$cases=@()
foreach($mode in @('Creative','Harmless','Survival','Challenging','Cruel','Adventure','MissingComponent')){
 Setup-OnFire @{cells=@()};$body.Position=Vec3 .5 65 -2.5
 $bodies=Read-Field $ex 'm_subsystemBodies';$bodies.GetType().GetMethod('AddBody',$flags).Invoke($bodies,@($body))|Out-Null
 if($mode-eq'MissingComponent'){(Read-Field $entity 'm_components').Remove($on)|Out-Null}
 $ownEntity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$ownBody=New-ObjectOf 'Game.ComponentBody';Set-Field $ownBody 'm_entity' $ownEntity;$ownBody.Position=Vec3 .5 65 .5
 $own=New-Blank 'Game.ComponentCreature';$model=New-Blank 'Game.ComponentHumanModel';Set-Field $model 'm_eyePosition' (Vec3 .5 66.5 .5);Set-Property $own 'ComponentBody' $ownBody;Set-Property $own 'ComponentCreatureModel' $model
 $info=New-Blank 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$settings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),$(if($mode-eq'MissingComponent'){'Survival'}else{$mode}));Set-Property $info 'WorldSettings' $settings
 $moving=New-Blank 'Game.SubsystemMovingBlocks';$field=$moving.GetType().GetField('m_movingBlockSets',$flags);$field.SetValue($moving,[Activator]::CreateInstance($field.FieldType));$resultField=$moving.GetType().GetField('m_result',$flags);$resultField.SetValue($moving,[Activator]::CreateInstance($resultField.FieldType))
 $miner=New-Blank 'Game.ComponentMiner';Set-Field $miner 'm_entity' $ownEntity;Set-Property $miner 'ComponentCreature' $own
 foreach($pair in @(@('m_subsystemGameInfo',$info),@('m_subsystemTerrain',$exSub),@('m_subsystemBodies',$bodies),@('m_subsystemMovingBlocks',$moving))){Set-Field $miner $pair[0] $pair[1]}
 $match=New-ObjectOf 'Game.SubsystemMatchBlockBehavior';Set-Field $match 'm_subsystemGameInfo' $info;Set-Field $match 'm_subsystemAudio' $exAudio
 $rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $match 'm_random' $rng
 (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add((Vec3 .5 66.5 .5))
 $ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 .5 66.5 .5),(Vec3 0 0 -1)))
 $frames=@();for($i=0;$i-lt20;$i++){
  try{$accepted=$match.OnUse($ray,$miner)}catch{throw $_.Exception.ToString()};$sounds=Read-Field $exAudio 'm_queuedSounds';$sound=if($sounds.Count-gt0){$sounds[$sounds.Count-1]}else{$null}
  $frames+=,[ordered]@{accepted=$accepted;duration=(Read-Field $on 'm_fireDuration');attacker=[Object]::ReferenceEquals($on.Attacker,$own);random=$rng.State;pitch=$(if($sound){$sound.Pitch}else{$null});sound_count=$sounds.Count}
 }
 $cases+=,[ordered]@{mode=$mode;has_component=($mode-ne'MissingComponent');challenging=([int]$settings.GameMode-ge3);frames=$frames}
}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$file=Join-Path $OutputDirectory 'matches.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='MATCHBODY24/1';assemblies=$hashes;scope='Actual MatchBlockBehavior.OnUse and Miner.Raycast against actual body; Inventory null to isolate fire/attacker/RNG/audio, no tool-count claim';cases=$cases}) -Depth 20 -Compress));$manifest=[ordered]@{format='MATCHBODY24/1';assemblies=$hashes;cases=$cases.Count;calls=140;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'matches-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
Write-Host 'Exported 140 actual original body-match uses'
