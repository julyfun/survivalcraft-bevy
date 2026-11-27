[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/rainsound24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Thermal @{name='rain-sound';boxes=,@(0,64,0,0,64,0,3);temperature=12;humidity=12;rain=0;season=0}
foreach($name in @('SharpDX.dll','SharpDX.XAudio2.dll')){$dest=Join-Path $runtime $name;[IO.File]::WriteAllBytes($dest,[IO.File]::ReadAllBytes((Join-Path $PackageDirectory $name)));[Reflection.Assembly]::LoadFrom($dest)|Out-Null}
$info=New-ObjectOf 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';Set-Property $info 'WorldSettings' $settings
Set-Property $info 'TotalElapsedGameTime' ([double]100);Set-Field $weather 'm_subsystemGameInfo' $info;Set-Field $weather 'm_subsystemAudio' $exAudio
Set-Field $weather 'm_precipitationStartTime' ([double]1000000);Set-Field $weather 'm_precipitationEndTime' ([double]::PositiveInfinity);Set-Field $weather 'm_precipitationRampTime' ([single]::PositiveInfinity)
$settings.AreWeatherEffectsEnabled=$true
$factor=[single]0;foreach($x in -7..7){foreach($z in -7..7){$distance=[single][Math]::Sqrt($x*$x+$z*$z);$factor=[single]($factor+$exAudio.CalculateVolume($distance,[single]1))}}
Set-Field $weather 'm_rainVolumeFactor' $factor
$update=$weather.GetType().GetMethod('UpdatePrecipitation',$flags).CreateDelegate([Action[single]],$weather);$timeType=$engine.GetType('Engine.Time')
$cases=@()
foreach($name in @('open','roof','edge','dry_climate','snow','half_rain','moving','two_listeners','muted','fade')){
 $sound=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Audio.Sound'));Set-Field $sound 'm_lock' ([object]::new());Set-Field $weather 'm_rainSound' $sound;Set-Field $weather 'm_targetRainSoundVolume' ([single]0)
 $frames=@();$time=[double]0
  $humidity=if($name-eq'dry_climate'){0}else{12};$exTerrain.SeasonTemperature=if($name-eq'snow'){-24}else{0}
  foreach($chunk in $exTerrain.AllocatedChunks){foreach($x in 0..15){foreach($z in 0..15){$height=if($name-eq'roof'-or($name-eq'edge'-and$chunk.Origin.X+$x-ge0)){73}else{64};$chunk.SetTopHeightFast($x,$z,$height);$chunk.SetTemperatureFast($x,$z,12);$chunk.SetHumidityFast($x,$z,$humidity)}}}
 foreach($i in 0..239){
  $dt=[single]$(if($i%53-eq0){0.25}else{1./60});$time+=[double]$dt
  $volume=[single]$(if($name-eq'muted'-and$i-ge60-and$i-lt160){0}elseif($name-eq'muted'){0.3}else{1})
  $intensity=[single]$(if($name-eq'half_rain'){0.5}elseif($name-eq'fade'-and$i-ge120){0}else{1})
  $listeners=Read-Field $exAudio 'm_listenerPositions';$listeners.Clear();$pos=if($name-eq'moving'){Vec3 ([single]($i/80.)) ([single](65+$i/60.)) 0.7}else{Vec3 0.5 66.5 0.5};$listeners.Add($pos)
  if($name-eq'two_listeners'){$listeners.Add((Vec3 3.2 68.1 -2.4))}
  $game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,$volume);$timeType.GetProperty('FrameStartTime',$sf).SetValue($null,$time);$timeType.GetProperty('FrameDuration',$sf).SetValue($null,$dt)
  Set-Property $weather 'PrecipitationIntensity' $intensity;$update.Invoke($dt)
  $positions=@();foreach($p in $listeners){$positions+=,@($p.X,$p.Y,$p.Z)}
  $frames+=,[ordered]@{time=$time;dt=$dt;settings=$volume;intensity=$intensity;listeners=$positions;target=(Read-Field $weather 'm_targetRainSoundVolume');volume=$sound.Volume;playing=($sound.State.ToString()-eq'Playing')}
 }
 $cases+=,[ordered]@{name=$name;frames=$frames};Write-Host "Captured original rain sound $name"
}
$doc=[ordered]@{format='RAINSOUND24/1';assemblies=$hashes;scope='Actual Weather.UpdatePrecipitation listener scan and BaseSound volume/play/pause with an inert real Sound (null native voice). Packed original climate and top heights, real Audio.CalculateVolume, no audio-device output. Scheduling is held fixed by controlled future/manual ramp fields.';normalization=$factor;cases=$cases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
