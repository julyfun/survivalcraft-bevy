# CPU scene for the original clothing Update/armor methods. Rendering is disabled
# through the original public DrawClothedTexture flag; no method body is changed.
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
function Setup-ClothingDynamics([string]$mode='Survival',[single]$level=1){
 Setup-Clothing;Initialize-ReferenceExplosions
 $script:clothingClock=New-Blank 'Game.SubsystemTime';$script:clothingInfo=New-Blank 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$settings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),$mode);Set-Property $clothingInfo 'WorldSettings' $settings
 $script:clothingPlayer=New-Blank 'Game.ComponentPlayer';$data=New-Blank 'Game.PlayerData';$data.Level=$level;$data.CharacterSkinName='CPU';Set-Property $clothingPlayer 'PlayerData' $data
 $script:clothingVitals=New-ObjectOf 'Game.ComponentVitalStats';$script:clothingLocomotion=New-ObjectOf 'Game.ComponentLocomotion';$script:clothingParticles=New-ObjectOf 'Game.SubsystemParticles'
 $script:clothingPicks=Read-Field $ex 'm_subsystemPickables';Set-Field $clothingPicks 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)));Set-Field $clothingPicks 'm_subsystemGameInfo' $clothingInfo
 Set-Field $exAudio 'm_subsystemTime' $clothingClock
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$font=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Media.BitmapFont'))
 foreach($name in @('Fonts/Pericles24','Fonts/Pericles32')){$cache.Invoke($null,@($name,$font))|Out-Null}
 $cache.Invoke($null,@('Widgets/MessageWidget',[System.Xml.Linq.XElement]::Parse([IO.File]::ReadAllText((Join-Path $root 'assets/imported/Widgets/MessageWidget.xml')))))|Out-Null
 $script:clothingMessages=New-ObjectOf 'Game.MessageWidget';$script:clothingGui=New-Blank 'Game.ComponentGui';Set-Field $clothingGui 'm_messageWidget' $clothingMessages;Set-Field $clothingGui 'm_subsystemAudio' $exAudio
 Set-Property $clothingPlayer 'ComponentBody' $clothingBody;Set-Property $clothingPlayer 'ComponentClothing' $clothing;Set-Property $clothingPlayer 'ComponentGui' $clothingGui
 Set-Property $clothingBody 'BoxSize' (Vec3 .5 1.77 .5);$clothingBody.Position=Vec3 .5 65 .5
 foreach($pair in @(@('m_componentPlayer',$clothingPlayer),@('m_componentGui',$clothingGui),@('m_subsystemGameInfo',$clothingInfo),@('m_subsystemTime',$clothingClock),@('m_componentVitalStats',$clothingVitals),@('m_componentLocomotion',$clothingLocomotion),@('m_subsystemPickables',$clothingPicks),@('m_subsystemParticles',$clothingParticles),@('m_subsystemTerrain',$exSub),@('m_subsystemAudio',$exAudio))){Set-Field $clothing $pair[0] $pair[1]}
 Set-Field $clothing 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 $texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'));foreach($n in @('Width','Height')){Set-Property $texture $n ([int]16)}
 foreach($name in @('m_innerClothedTexture','m_outerClothedTexture')){$rt=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.RenderTarget2D'));foreach($n in @('Width','Height')){Set-Property $rt $n ([int]16)};Set-Field $clothing $name $rt}
 Set-Field $clothing 'm_skinTexture' $texture;Set-Field $clothing 'm_skinTextureName' 'CPU';$clothingType.GetField('DrawClothedTexture',$sf).SetValue($null,$false)
 $blocksTexture=New-Blank 'Game.SubsystemBlocksTexture';Set-Property $blocksTexture 'BlocksTexture' $texture
 $project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$list=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 foreach($s in @($exSub,$blocksTexture,$clothingClock,$clothingInfo,$clothingPicks,$clothingParticles,$exAudio)){$list.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $list
 $null=$exTerrain.AllocateChunk(0,0)
 $game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5);$game.GetType('Game.LightingManager').GetMethod('CalculateLightingTables',$sf).Invoke($null,@())|Out-Null
}
function Clothing-DynamicsSnapshot{
 $s=Clothing-Snapshot;$s['random']=(Read-Field $clothing 'm_random').State;$s['last_time']=(Read-Field $clothing 'm_lastTotalElapsedGameTime');$s['particles']=(Read-Field $clothingParticles 'm_particleSystems').Count
 $messages=@();foreach($m in (Read-Field $clothingMessages 'm_messages')){$messages+=,[ordered]@{text=$m.LabelWidget.Text;blinking=$m.Blinking}}
 $s['messages']=$messages;$s['drops']=@($clothingPicks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=@($_.Position.X,$_.Position.Y,$_.Position.Z)}})
 return $s
}
