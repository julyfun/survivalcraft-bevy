# Declared downstream entity template subset. All original component Load methods run unchanged.
function Initialize-NaturalFactory {
 $engine.GetType('Engine.Log').GetMethod('AddLogSink').Invoke($null,@([NaturalProbeLog]::new()))|Out-Null
 $script:naturalProject=$exSub.Project;$subs=Read-Field $naturalProject 'm_subsystems'
 Set-Field $naturalProject 'm_gameDatabase' ($game.GetType('Game.DatabaseManager').GetProperty('GameDatabase').GetValue($null));$field=$naturalProject.GetType().GetField('m_entities',$flags);Set-Field $naturalProject 'm_entities' ([Activator]::CreateInstance($field.FieldType))
 foreach($type in @('Game.SubsystemMovingBlocks','Game.SubsystemTimeOfDay','Game.SubsystemPlayerStats','Game.SubsystemPickables','Game.SubsystemAmbientSounds','Game.SubsystemParticles','Game.SubsystemBlockBehaviors','Game.SubsystemWaterBlockBehavior')){
  if(!@($subs|Where-Object{$_.GetType().FullName-eq$type}).Count){$o=New-ObjectOf $type;$subs.Add($o);Set-Field $o 'm_project' $naturalProject}
 }
 $script:naturalManager=New-ObjectOf 'Game.SubsystemSpawn';$subs.Add($naturalManager);Set-Field $naturalManager 'm_project' $naturalProject
 $subs.Add($natural);$subs.Add($sky);Set-Field $sky 'm_project' $naturalProject
 Set-Field $natural 'm_subsystemSpawn' $naturalManager
 Set-Field $naturalManager 'm_subsystemTerrain' $exSub;Set-Field $naturalManager 'm_subsystemGameInfo' $navInfo;Set-Field $naturalManager 'm_subsystemTime' $clock
 (Read-Field $navBodies 'm_areaByComponentBody').Clear();(Read-Field $navBodies 'm_componentBodiesByArea').Clear()
 $script:naturalDictionary=$game.GetType('Game.DatabaseManager').GetField('m_valueDictionaries',$sf).GetValue($null)
 $models=@();$textures=@();$names=@($blocks[118].EggTypes|ForEach-Object{$_.TemplateName})
 foreach($name in $names){$v=$naturalDictionary[$name];foreach($part in $v){if($part.Value-is[Collections.IDictionary]){continue};if($part.Value.GetType().FullName-eq'TemplatesDatabase.ValuesDictionary'-and$part.Value.ContainsKey('ModelName')){$models+=([string]$part.Value['ModelName']-replace '^Models/','');$textures+=[string]$part.Value['TextureOverride']}}}
 . (Join-Path $PSScriptRoot 'reference_shapes.ps1');Initialize-ReferenceShapes -ExtraModels @($models|Select-Object -Unique) -ExtraOnly
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');foreach($name in @($textures|Where-Object{$_}|Select-Object -Unique)){$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'));$cache.Invoke($null,@([string]$name,$texture))|Out-Null}
 foreach($name in $names){$old=$naturalDictionary[$name];$v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v.DatabaseObject=$old.DatabaseObject
  foreach($key in @('Body','Spawn','Creature','Health','Locomotion','CreatureSounds','OnFire','FourLeggedModel','BirdModel','FishModel','FlightlessBirdModel','HumanModel')){if($old.ContainsKey($key)){$v[$key]=$old[$key]}}
  $naturalDictionary[$name]=$v
 }
 [NaturalProbe]::Observe($naturalProject)
 $smoke=$game.GetType('Game.DatabaseManager').GetMethod('CreateEntity',[type[]]@($entities.GetType('GameEntitySystem.Project'),[string],[bool])).Invoke($null,@($naturalProject,[string]'Duck',[bool]$true));$smoke.Dispose()

}
function Setup-NaturalFactory($h,[int]$location){
 foreach($e in @($naturalProject.Entities)){$naturalProject.RemoveEntity($e,$false)}
 [NaturalProbe]::Added.Clear()
 $script:groupTerrain=[NaturalProbe]::GroupWorld($h,$location);Set-Property $exSub 'Terrain' $groupTerrain
 Set-Property $sky 'SkyLightIntensity' ([single]$h.sky);Set-Property $sky 'SkyLightValue' ([int]$(if($h.sky-lt0.1){0}else{15}));$generator.Shore=[single]$h.shore
}
