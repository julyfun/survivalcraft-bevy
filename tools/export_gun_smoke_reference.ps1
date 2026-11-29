[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/gun-smoke-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
$game.GetType('Game.ContentManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/GunSmokeParticle',$texture))|Out-Null
# Declared all-white constructor lighting. Graphics shading is separately adapted in Bevy.
$intensities=$game.GetType('Game.LightingManager').GetField('LightIntensityByLightValue',$sf).GetValue($null);foreach($i in 0..15){$intensities[$i]=[single]1}
function V($v){return ,@($v.X,$v.Y,$v.Z)}
$cases=@()
foreach($dt in @([single](1./30.),[single]0.1)){
 if($null-eq$dt-or$dt-le0){throw 'Invalid original particle timestep'}
 foreach($seed in @(0,42,-9217)){
  $direction=Vec3 .1 .2 -1;$position=Vec3 .5 66 .5
  $pool=[Activator]::CreateInstance($game.GetType('Game.GunSmokeParticleSystem'),@($exSub,$position,$direction))
  $random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed));Set-Field $pool 'm_random' $random
  $frames=@()
  foreach($tick in 1..120){
   $done=$pool.Simulate($dt);$particles=@()
   foreach($p in (Read-Field $pool 'm_particles')){$particles+=,[ordered]@{active=$p.IsActive;position=(V $p.Position);velocity=(V $p.Velocity);time=$p.Time;duration=$p.Duration;size=$p.Size.X;slot=$p.TextureSlot;flip_x=$p.FlipX;flip_y=$p.FlipY}}
   if($particles.Count-ne50){throw 'Original smoke particles were not captured'}
   $frames+=,[ordered]@{tick=$tick;done=$done;random=$random.State;time=(Read-Field $pool 'm_time');generate=(Read-Field $pool 'm_toGenerate');particles=$particles}
  }
  $cases+=,[ordered]@{seed=$seed;dt=$dt;position=(V $position);direction=(V $direction);frames=$frames}
 }
}
$doc=[ordered]@{format='GUN-SMOKE24/1';assemblies=$hashes;scope='Unmodified GunSmokeParticleSystem constructor and Simulate, all 50 particles and RNG. Controlled white lighting, direction, seed and dt; no GPU drawing/audio or full scheduler.';cases=$cases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=6;frames=720;particle_states=36000}) -Depth 8))
