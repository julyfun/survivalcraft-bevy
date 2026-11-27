[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/materialaudio24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$timeType=$engine.GetType('Engine.Time');$soundVolume=$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf)
function Set-ObservedClock([double]$time){
 $frequency=[Diagnostics.Stopwatch]::Frequency;$ticks=[Diagnostics.Stopwatch]::GetTimestamp()-[long]($time*$frequency)
 $timeType.GetField('m_startTicks',$sf).SetValue($null,$ticks)
}
function Congestion-Snapshot {
 $result=[ordered]@{};$states=Read-Field $exAudio 'm_congestions'
 foreach($name in @($states.Keys|Sort-Object)){$s=$states[$name];$result[$name]=[ordered]@{last_update=$s.LastUpdateTime;last_played=$s.LastPlayedTime;last_volume=$s.LastPlayedVolume;value=$s.Value}}
 return ,$result
}
$traces=@()
foreach($kind in @('normal','muted','quiet','factor','fixed','future','negative-delay')){
 Setup-MaterialAudio;Set-Field $exAudio 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $frames=@()
 for($i=0;$i-lt18;$i++){
  $clockTime=[double](10+$i*0.05);Set-Field $clock 'm_gameTime' $clockTime
  $volume=[single]$(if($kind-eq'muted'-and$i-ge3-and$i-lt10){0}else{1})
  $factor=[single]$(if($kind-eq'factor'-and$i-ge3-and$i-lt10){2}else{1});Set-Property $clock 'GameTimeFactor' $factor
  Set-Property $clock 'FixedTimeStep' $(if($kind-eq'fixed'-and$i-ge3-and$i-lt10){[Nullable[single]][single]0.1}else{$null})
  $soundVolume.SetValue($null,$volume);$added=@()
  foreach($name in @('Audio/Conformance/NoDevice/A','Audio/Conformance/NoDevice/B')){
   $level=[single]$(if($kind-eq'quiet'){0.05}elseif($name.EndsWith('/B')){0.05000001}else{0.8})
   $delay=[single]$(if($kind-eq'future'){0.12}elseif($kind-eq'negative-delay'){-0.1}else{0})
   # These deliberately absent names prevent device playback in AudioManager's
   # existing catch path. Queue, audibility and congestion methods stay intact.
   $exAudio.PlaySound($name,$level,[single]0.1,[single]0,$delay)
   $added+=,[ordered]@{name=$name;volume=$level;pitch=[single]0.1;pan=[single]0;at=($clockTime+[double]$delay)}
  }
  Set-ObservedClock ($i*0.05+0.25)
  $exAudio.Update([single]0.05)
  $next=Read-Field $exAudio 'm_nextSoundTime'
  $frames+=,[ordered]@{game_time=$clockTime;settings=$volume;factor=$factor;fixed=($kind-eq'fixed'-and$i-ge3-and$i-lt10);added=$added;queued=(Queued-Sounds);next=$(if($next-eq[double]::MaxValue){$null}else{$next});congestions=(Congestion-Snapshot)}
 }
 $traces+=,[ordered]@{name=$kind;frames=$frames}
}
$congestion=@();$method=$game.GetType('Game.SubsystemAudio').GetMethod('UpdateCongestion',$flags)
foreach($kind in @('burst','threshold','decay','clock-backward','future-last-play','higher-volume','zero-last-update')){
 Setup-MaterialAudio;$type=$game.GetType('Game.SubsystemAudio').GetNestedType('Congestion',[Reflection.BindingFlags]::NonPublic);$state=[Activator]::CreateInstance($type,$true)
 $state.LastUpdateTime=[double]$(if($kind-eq'zero-last-update'){0}else{1});$state.LastPlayedTime=[double]$(if($kind-in@('future-last-play','higher-volume')){100}else{0});$state.LastPlayedVolume=[single]0.8;$state.Value=[single]$(if($kind-eq'threshold'){6}else{0})
 (Read-Field $exAudio 'm_congestions').Add('Probe',$state);$frames=@()
 for($i=0;$i-lt30;$i++){
  $before=Congestion-Snapshot;$level=[single]$(if($kind-eq'higher-volume'){0.9}else{0.5})
  $target=[double]$(if($kind-eq'clock-backward'){0.5-$i*0.001}elseif($kind-eq'decay'){1.1+$i*0.11}else{1.01+$i*0.001})
  Set-ObservedClock $target;$accepted=$method.Invoke($exAudio,@('Probe',$level));$after=Congestion-Snapshot
  $frames+=,[ordered]@{before=$before['Probe'];volume=$level;clock=$after['Probe'].last_update;accepted=$accepted;after=$after['Probe']}
 }
 $congestion+=,[ordered]@{name=$kind;frames=$frames}
}
$doc=[ordered]@{format='AUDIO-QUEUE24/1';assemblies=$hashes;scope='Unmodified SubsystemAudio.Update/PlaySound/private UpdateCongestion. Absent probe asset names exercise original AudioManager catch path without device playback. Engine.Time reads the real stopwatch; controlled offset and actual in-method LastUpdateTime are recorded as replay inputs. Those observed timestamps are intentionally not byte-repeatable.';traces=$traces;congestion=$congestion}
$file=Join-Path $OutputDirectory 'queue-runtime.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
Write-Host "Original queue traces $($traces.Count), congestion traces $($congestion.Count)"
$manifest=[ordered]@{format='AUDIO-QUEUE24/1';assemblies=$hashes;queue_traces=$traces.Count;queue_frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;congestion_traces=$congestion.Count;congestion_calls=($congestion|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;observed_realtime_inputs=$true;byte_repeatable=$false;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'queue-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
