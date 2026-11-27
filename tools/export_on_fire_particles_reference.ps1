[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/onfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
function V($v){return ,@($v.X,$v.Y,$v.Z)}
$cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$cache.Invoke($null,@('Textures/FireParticle',[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))))|Out-Null
$pool=New-ObjectOf 'Game.OnFireParticleSystem';$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $pool 'm_random' $rng;$frames=@()
for($i=0;$i-lt240;$i++){
 $visible=($i-ge10-and($i-lt60-or$i-ge90));$stopped=($i-ge180);$dt=[single]$(if($i%17-eq0){.1}else{1./30});$position=Vec3 (.5+($i%7)*.125) (65+($i%3)*.25) -.5;$radius=[single]$(if($i%2-eq0){.25}else{.6})
 $pool.Position=$position;$pool.Radius=$radius;$pool.IsStopped=$stopped;Set-Field $pool 'm_visible' $visible;$finished=$pool.Simulate($dt)
 $particles=@();foreach($p in (Read-Field $pool 'm_particles')){$particles+=,[ordered]@{active=$p.IsActive;position=(V $p.Position);velocity=(V $p.Velocity);size=$p.Size.X;time=$p.Time;duration=$p.Duration;slot=$p.TextureSlot;flip_x=$p.FlipX;flip_y=$p.FlipY}}
 $frames+=,[ordered]@{dt=$dt;visible=$visible;stopped=$stopped;position=(V $position);radius=$radius;finished=$finished;generate=(Read-Field $pool 'm_toGenerate');random=$rng.State;particles=$particles}
}
$file=Join-Path $OutputDirectory 'particles.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='ONFIREPART24/1';assemblies=$hashes;scope='Actual OnFireParticleSystem.Simulate, explicit previous-draw visibility input, original 25-particle pool';frames=$frames}) -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='ONFIREPART24/1';assemblies=$hashes;frames=$frames.Count;particle_states=($frames.Count*25);sha256=(Get-FileHash $file).Hash.ToLowerInvariant();texture_sha256=(Get-FileHash (Join-Path $root 'assets/imported/Textures/FireParticle.png')).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'particles-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
Write-Host 'Exported original burning-body particles: 240 frames / 6000 states'
