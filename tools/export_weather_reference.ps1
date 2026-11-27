[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/weather24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Thermal @{name='weather';boxes=,@(0,64,0,0,64,0,3);temperature=12;humidity=12;rain=0;season=0}
$info=New-ObjectOf 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$seasons=New-ObjectOf 'Game.SubsystemSeasons'
Set-Property $info 'WorldSettings' $settings;Set-Field $seasons 'm_subsystemGameInfo' $info
Set-Field $weather 'm_subsystemGameInfo' $info;Set-Field $weather 'm_subsystemSeasons' $seasons
# The real scheduler also smooths its listener sound. Supply an inert real Sound
# with no source voice, and keep only its real-time listener scan clock paused.
$sound=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Audio.Sound'))
Set-Field $sound 'm_lock' ([object]::new());Set-Field $weather 'm_rainSound' $sound;Set-Field $weather 'm_rainVolumeFactor' ([single]1)
$engine.GetType('Engine.Time').GetProperty('FrameStartTime',$sf).SetValue($null,[double]0)
$engine.GetType('Engine.Time').GetProperty('FrameDuration',$sf).SetValue($null,[single]0)
$precip=$weather.GetType().GetMethod('UpdatePrecipitation',$flags).CreateDelegate([Action[single]],$weather)
$fog=$weather.GetType().GetMethod('UpdateFog',$flags).CreateDelegate([Action[single]],$weather)
function Snapshot-Weather {
 $end=Read-Field $weather 'm_precipitationEndTime';$fogEnd=Read-Field $weather 'm_fogEndTime'
 return [ordered]@{precipitation_start=(Read-Field $weather 'm_precipitationStartTime');precipitation_end=$(if([double]::IsPositiveInfinity($end)){$null}else{$end});precipitation_ramp=(Read-Field $weather 'm_precipitationRampTime');precipitation=$weather.PrecipitationIntensity;lightning=(Read-Field $weather 'm_lightningIntensity');fog_start=(Read-Field $weather 'm_fogStartTime');fog_end=$(if([double]::IsPositiveInfinity($fogEnd)){$null}else{$fogEnd});fog_ramp=(Read-Field $weather 'm_fogRampTime');fog_intensity=$weather.FogIntensity;fog_progress=$weather.FogProgress;fog_seed=$weather.FogSeed;precipitation_started=$weather.IsPrecipitationStarted;fog_started=$weather.IsFogStarted;random=(Read-Field $weather 'm_random').State}
}
function Reset-Weather([int]$seed,[int]$season,[bool]$hard,[bool]$enabled){
 Set-Field $weather 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($seed)))
 Set-Property $seasons 'Season' ([Enum]::ToObject($game.GetType('Game.Season'),$season))
 $settings.StartingPositionMode=[Enum]::ToObject($game.GetType('Game.StartingPositionMode'),$(if($hard){2}else{0}));$settings.AreWeatherEffectsEnabled=$enabled
 foreach($name in @('m_precipitationStartTime','m_precipitationEndTime','m_fogStartTime','m_fogEndTime')){Set-Field $weather $name ([double]0)}
 foreach($name in @('m_precipitationRampTime','m_fogRampTime')){Set-Field $weather $name ([single]25)}
 Set-Field $weather 'm_lightningIntensity' ([single]0)
 foreach($name in @('PrecipitationIntensity','FogIntensity','FogProgress')){Set-Property $weather $name ([single]0)}
 Set-Property $weather 'FogSeed' ([int]0);Set-Property $info 'TotalElapsedGameTime' ([double]0)
}
$cases=@()
foreach($seed in @(1,42,9217)){foreach($season in 0..3){foreach($hard in @($false,$true)){
 Reset-Weather $seed $season $hard $true;$frames=@()
 for($i=0;$i-lt400;$i++){$elapsed=[double](($i+1)*15);Set-Property $info 'TotalElapsedGameTime' $elapsed;$precip.Invoke([single]15);$fog.Invoke([single]15);$frames+=,[ordered]@{elapsed=$elapsed;state=(Snapshot-Weather)}}
 $cases+=,[ordered]@{name="schedule-$seed-$season-$hard";seed=$seed;season=$season;hard=$hard;dt=[single]15;enabled=$true;initial=$null;frames=$frames};Write-Host "Captured weather schedule $seed $season $hard"
}}}
foreach($season in 0..3){
 Reset-Weather 42 $season $false $true
 Set-Field $weather 'm_precipitationStartTime' ([double]2);Set-Field $weather 'm_precipitationEndTime' ([double]18);Set-Field $weather 'm_precipitationRampTime' ([single]3)
 Set-Field $weather 'm_fogStartTime' ([double]4);Set-Field $weather 'm_fogEndTime' ([double]22);Set-Field $weather 'm_fogRampTime' ([single]4)
 $initial=Snapshot-Weather;$frames=@();$dt=[single](1./30);$elapsed=[double]0
 for($i=0;$i-lt900;$i++){$elapsed+=[double]$dt;Set-Property $info 'TotalElapsedGameTime' $elapsed;$settings.AreWeatherEffectsEnabled=($i-lt300-or$i-ge360);$precip.Invoke($dt);$fog.Invoke($dt);$frames+=,[ordered]@{elapsed=$elapsed;enabled=$settings.AreWeatherEffectsEnabled;state=(Snapshot-Weather)}}
 $cases+=,[ordered]@{name="ramps-$season";seed=42;season=$season;hard=$false;dt=$dt;enabled=$true;initial=$initial;frames=$frames}
}
Reset-Weather 42 0 $false $true;$manual=@();$dt=[single](1./30);$elapsed=[double]100
foreach($i in 0..269){
 Set-Property $info 'TotalElapsedGameTime' $elapsed
 switch($i){0{$weather.ManualPrecipitationStart();$weather.ManualFogStart()};90{$weather.ManualPrecipitationEnd();$weather.ManualFogEnd()};180{$weather.ManualPrecipitationStart();$weather.ManualFogStart()}}
 $precip.Invoke($dt);$fog.Invoke($dt);$manual+=,[ordered]@{elapsed=$elapsed;state=(Snapshot-Weather)};$elapsed+=[double]$dt
}
# Genuine shaft queries use the original packed climate and top-height fields.
$queries=@();$chunk=$exTerrain.GetChunkAtCell(0,0)
foreach($temperature in @(0,4,8,9,12,15)){foreach($humidity in @(0,4,8,9,12,15)){foreach($seasonTemperature in @(-24,-4,0)){foreach($height in @(0,64,68,100,180,255)){foreach($intensity in @(0,0.5,1)){
 $chunk.SetTemperatureFast(0,0,$temperature);$chunk.SetHumidityFast(0,0,$humidity);$chunk.SetTopHeightFast(0,0,$height);$exTerrain.SeasonTemperature=$seasonTemperature;Set-Property $weather 'PrecipitationIntensity' ([single]$intensity)
 $shaft=$weather.GetPrecipitationShaftInfo(0,0);$queries+=,[ordered]@{temperature=$temperature;humidity=$humidity;season_temperature=$seasonTemperature;height=$height;global_intensity=[single]$intensity;kind=[int]$shaft.Type;intensity=$shaft.Intensity;y_limit=$shaft.YLimit}
}}}}}
# Actual Save then actual Load reaches all persisted fields before the missing
# Audio/Rain resource intentionally stops device-side initialization.
$loads=@();$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
foreach($subsystem in @($info,$exSub,(New-Blank 'Game.SubsystemBlocksScanner'),$sky,$clock,$exAudio,$seasons,(New-ObjectOf 'Game.SubsystemParticles'))){$subs.Add($subsystem);Set-Field $subsystem 'm_project' $project};Set-Field $project 'm_subsystems' $subs
foreach($level in @([single]0,[single]0.8)){
 Set-Property $weather 'PrecipitationIntensity' $level;Set-Property $weather 'FogIntensity' ([single]0.4);Set-Property $weather 'FogProgress' ([single]0.2)
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$weather.GetType().GetMethod('Save',$flags).Invoke($weather,(,$values))|Out-Null
 $loaded=New-ObjectOf 'Game.SubsystemWeather';Set-Field $loaded 'm_project' $project;Set-Property $loaded 'PrecipitationIntensity' ([single]::NaN)
 $stopped=$false;try{$loaded.GetType().GetMethod('Load',$flags).Invoke($loaded,(,$values))|Out-Null}catch{if($_.Exception.ToString()-notmatch 'Audio/Rain'){throw};$stopped=$true}
 if(!$stopped-or[single]::IsNaN($loaded.PrecipitationIntensity)){throw 'Weather Load did not reach its expected audio boundary'}
 $loads+=,[ordered]@{saved_precipitation=$level;saved_fog_intensity=[single]0.4;saved_fog_progress=[single]0.2;loaded_precipitation=$loaded.PrecipitationIntensity;loaded_fog_intensity=$loaded.FogIntensity;loaded_fog_progress=$loaded.FogProgress;stopped_before_audio_initialization=$stopped;save_uses_weather_intensity=$values.ContainsKey('WeatherIntensity');save_uses_precipitation_intensity=$values.ContainsKey('PrecipitationIntensity')}
}
$doc=[ordered]@{format='WEATHER24/1';assemblies=$hashes;scope='Actual unmodified UpdatePrecipitation and UpdateFog with real seeded RNG, real manual controls and packed-terrain shaft queries. Listener scan clock paused; inert real Sound has no device source. Actual Save/Load persisted fields stop before missing Audio/Rain initialization. Lightning, terrain freeze/thaw and presentation are separate scopes.';cases=$cases;manual=$manual;manual_dt=$dt;manual_seed=42;queries=$queries;loads=$loads}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;manual_frames=$manual.Count;shaft_queries=$queries.Count}) -Depth 10))
