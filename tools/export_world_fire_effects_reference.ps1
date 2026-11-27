[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/worldfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Save-Reference($name,$doc){
 $file=Join-Path $OutputDirectory ($name+'.json');[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
}
# Original furnace lifecycle, deliberately 64 <-> 65 so no unrelated entity factory runs.
Setup-Fire;$furnace=New-ObjectOf 'Game.SubsystemFurnaceBlockBehavior';Set-Field $furnace 'm_project' (Read-Field $fire 'm_project');$values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$furnace.GetType().GetMethod('Load',$flags).Invoke($furnace,(,$values))|Out-Null
$parts=Read-Field $furnace 'm_subsystemParticles';$life=@();$old=$null
foreach($action in @('generated_cold','added_hot','modified_rotation','removed_hot','generated_hot','discard')){
 switch($action){
  'generated_cold' {$furnace.OnBlockGenerated(64,0,65,0,$false)}
  'added_hot' {$furnace.OnBlockAdded(65,64,0,65,0);$old=(Read-Field $furnace 'm_particleSystemsByCell')[(Point @(0,65,0))]}
  'modified_rotation' {$furnace.OnBlockModified((65-bor(3-shl14)),65,0,65,0)}
  'removed_hot' {$furnace.OnBlockRemoved(65,64,0,65,0)}
  'generated_hot' {$furnace.OnBlockGenerated((65-bor(2-shl14)),0,65,0,$true)}
  'discard' {$furnace.OnChunkDiscarding($exTerrain.GetChunkAtCell(0,0))}
 }
 $systems=@();foreach($kv in (Read-Field $furnace 'm_particleSystemsByCell').GetEnumerator()){$systems+=,[ordered]@{point=(V $kv.Key);position=(V (Read-Field $kv.Value 'm_position'));size=(Read-Field $kv.Value 'm_size');distance=(Read-Field $kv.Value 'm_maxVisibilityDistance');same_as_added=[Object]::ReferenceEquals($old,$kv.Value)}}
 $life+=,[ordered]@{action=$action;systems=$systems;registered=(Read-Field $parts 'm_particleSystems').Count;old_registered=($old-and$parts.ContainsParticleSystem($old));old_stopped=$(if($old){$old.IsStopped}else{$false})}
}
# Real Draw, CPU batches only, no renderer flush or graphics device.
$draws=@();$camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewDirection' (Vec3 0 0 1);Set-Field $camera 'm_viewUp' (Vec3 0 1 0)
foreach($distance in @([single]16,[single]256)){
 $pool=[Activator]::CreateInstance($game.GetType('Game.FireParticleSystem'),@((Vec3 .5 65.2 .5),[single]0.15,$distance));$parts.AddParticleSystem($pool)
 foreach($delta in @(@(0,0,-.50001),@(0,0,-.5),@(0,0,-.49999),@(0,0,16),@(0,0,16.00001),@(16,0,1),@(0,0,256),@(0,0,256.0001),@(256,0,1),@(0,0,0))){
  $pos=(Vec3 .5 65.2 .5)-(Vec3 $delta[0] $delta[1] $delta[2]);Set-Field $camera 'm_viewPosition' $pos;Set-Field $pool 'm_visible' $false;$pool.Draw($camera)
  $draws+=,[ordered]@{distance=$distance;position=@(.5,[single]65.2,.5);camera=(V $pos);forward=@(0,0,1);visible=(Read-Field $pool 'm_visible')}
 }
}
$sim=@();$pool=[Activator]::CreateInstance($game.GetType('Game.FireParticleSystem'),@((Vec3 .5 65.2 .5),[single]0.15,[single]16));$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $pool 'm_random' $rng
for($i=0;$i-lt240;$i++){
 $visible=($i-ge20-and($i-lt70-or$i-ge110));$dt=[single]$(if($i%17-eq0){.1}else{1./30});$pool.IsStopped=($i-ge180);Set-Field $pool 'm_visible' $visible;$finished=$pool.Simulate($dt)
 $particles=@();foreach($p in (Read-Field $pool 'm_particles')){$particles+=,[ordered]@{active=$p.IsActive;position=(V $p.Position);size=$p.Size.X;time=$p.Time;ttl=$p.TimeToLive;speed=$p.Speed;slot=$p.TextureSlot;flip_x=$p.FlipX;flip_y=$p.FlipY}}
 $sim+=,[ordered]@{dt=$dt;visible=$visible;stopped=$pool.IsStopped;finished=$finished;age=(Read-Field $pool 'm_age');generate=(Read-Field $pool 'm_toGenerate');random=$rng.State;particles=$particles}
}
Save-Reference 'furnace' ([ordered]@{format='WORLDFURNACE24/1';assemblies=$hashes;scope='Actual furnace Load/lifecycle, FireParticleSystem.Draw CPU batches and Simulate; no GPU flush/audio';lifecycle=$life;draws=$draws;position=@(.5,[single]65.2,.5);size=[single]0.15;frames=$sim})
# Fire audio: actual fire simulation with long-lived original fuel 150 below each fire.
$output=@()
foreach($count in @(0,1,7,256)){
 Setup-Fire;$frames=@();$actions=@()
 for($n=0;$n-lt$count;$n++){$x=$n%16;$z=[int][Math]::Floor($n/16);$exTerrain.SetCellValueFast($x,64,$z,150);$exTerrain.SetCellValueFast($x,65,$z,104);$fire.OnBlockGenerated(104,$x,65,$z,$false)}
 for($tick=0;$tick-lt180;$tick++){
  $dt=[single]$(if($count-eq256-and$tick%5-eq0){2.}elseif($tick%17-eq0){.1}else{1./30})
  $listener=Vec3 $(if($tick-lt70){.5}elseif($tick-lt110){24}else{2}) 66 $(if($tick-lt110){.5}else{1})
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($listener)
  if($count-eq7-and$tick-eq25){$exSub.ChangeCell(2,65,0,0);$actions+=,[ordered]@{tick=$tick;point=@(2,65,0);value=0}}
  if($count-eq7-and$tick-eq28){$exSub.ChangeCell(2,65,0,104);$actions+=,[ordered]@{tick=$tick;point=@(2,65,0);value=104}}
  if($count-eq7-and$tick-eq45){for($x=0;$x-lt7;$x++){$exSub.ChangeCell($x,65,0,0);$actions+=,[ordered]@{tick=$tick;point=@($x,65,0);value=0}}}
  if($count-eq7-and$tick-eq55){$exSub.ChangeCell(1,65,0,104);$actions+=,[ordered]@{tick=$tick;point=@(1,65,0);value=104}}
  $elapsed += [double]$dt;Set-Field $time 'm_gameTime' $elapsed;Set-Field $time 'm_gameTimeDelta' $dt;$fire.Update($dt)
  $copy=Read-Field $fire 'm_firePointsCopy';$cp=@();for($j=0;$j-lt$copy.Count;$j++){$cp+=,(V $copy.Array[$j])}
  $frames+=,[ordered]@{tick=$tick;dt=$dt;listener=(V $listener);copy=$cp;index=(Read-Field $fire 'm_copyIndex');remainder=(Read-Field $fire 'm_remainderToScan');intensity=(Read-Field $fire 'm_fireSoundIntensity');volume=(Read-Field $fire 'm_fireSoundVolume')}
 }
 $output+=,[ordered]@{count=$count;actions=$actions;frames=$frames}
}
foreach($name in @('SharpDX.dll','SharpDX.XAudio2.dll')){
 $bytes=[IO.File]::ReadAllBytes((Join-Path $PackageDirectory $name));$destination=Join-Path $runtime $name;if(!(Test-Path $destination)) {[IO.File]::WriteAllBytes($destination,$bytes)}elseif((Get-FileHash $destination).Hash-ne(Get-FileHash (Join-Path $PackageDirectory $name)).Hash){throw "Reference dependency differs: $name"};$hashes[$name]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant();$null=[Reflection.Assembly]::LoadFrom((Join-Path $runtime $name))
}
$mix=@();$ambient=New-ObjectOf 'Game.SubsystemAmbientSounds'
foreach($field in @('m_fireSound','m_waterSound','m_magmaSound')){
 $sound=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Audio.Sound'));Set-Field $sound 'm_lock' ([object]::new());Set-Field $ambient $field $sound
}
$sound=Read-Field $ambient 'm_fireSound';$timeType=$engine.GetType('Engine.Time')
for($i=0;$i-lt240;$i++){
 $dt=[single]$(if($i%17-eq0){.5}else{1./30});$volume=[single]$(if($i-lt50){1}elseif($i-lt100){.3}elseif($i-lt140){0}else{1});$target=[single]$(if($i-lt20){75}elseif($i-lt70){.4}elseif($i-lt160){0}else{.025})
 $game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,$volume);$timeType.GetProperty('FrameDuration',$sf).SetValue($null,$dt);$ambient.FireSoundVolume=$target;$ambient.Update($dt)
 $mix+=,[ordered]@{dt=$dt;settings_volume=$volume;target=$target;volume=$sound.Volume;playing=($sound.State.ToString()-eq'Playing');reset=$ambient.FireSoundVolume}
}
Save-Reference 'sound' ([ordered]@{format='WORLDFIRESOUND24/1';assemblies=$hashes;scope='Actual FireBlockBehavior.Update sound scanning, listener movement, Dictionary remove/readd and 50-cell cap. Original fuel 150 prevents unrelated burn-outs. Actual AmbientSounds.Update and BaseSound.Volume/Play/Pause use Sound objects with a null native voice (no audio I/O), unmodified methods.';cases=$output;mix_frames=$mix})
$manifest=[ordered]@{assemblies=$hashes;furnace_sha256=(Get-FileHash (Join-Path $OutputDirectory 'furnace.json')).Hash.ToLowerInvariant();sound_sha256=(Get-FileHash (Join-Path $OutputDirectory 'sound.json')).Hash.ToLowerInvariant();furnace_frames=240;furnace_particle_states=2400;draw_queries=$draws.Count;sound_frames=720}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
Write-Host 'Exported actual furnace lifecycle/Draw/particles and world-fire sound scan'
