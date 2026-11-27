[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/fire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Fire
$cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$cache.Invoke($null,@('Textures/FireParticle',[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))))|Out-Null
$renderer=[Activator]::CreateInstance($game.GetType('Game.ScreenSpaceFireRenderer'),@([int]200));$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $renderer 'm_random' $rng
$renderer.ParticleSize=32;$renderer.ParticleSpeed=[single]1.9*32;$renderer.ParticlesPerSecond=24;$renderer.MinTimeToLive=[single]::PositiveInfinity;$renderer.MaxTimeToLive=[single]::PositiveInfinity;$renderer.ParticleAnimationOffset=1;$renderer.ParticleAnimationPeriod=3;$renderer.Origin=Vec2 0 112;$renderer.Width=32;$renderer.CutoffPosition=0
$frames=@();foreach($i in 0..239){
 $dt=[single]$(if($i%17-eq0){.1}else{1./30});$renderer.Update($dt)
 $particles=@();foreach($q in (Read-Field $renderer 'm_particles')){$particles+=,[ordered]@{active=$q.Active;position=@($q.Position.X,$q.Position.Y);size=$q.Size.X;speed=$q.Speed;slot=$q.TextureSlot;flip_x=$q.FlipX;flip_y=$q.FlipY;animation=$q.AnimationTime;ttl_nan=[single]::IsNaN($q.TimeToLive)}}
 $frames+=,[ordered]@{dt=$dt;generate=(Read-Field $renderer 'm_toGenerate');random=$rng.State;particles=$particles}
}
$data=[ordered]@{format='FIREATLAS24/1';assemblies=$hashes;scope='Actual 200-particle ScreenSpaceFireRenderer.Update with original AnimateFireBlocksTexture parameters at 32 pixel tile size; CPU texture tag, no GPU draw';frames=$frames}
$file=Join-Path $OutputDirectory 'atlas.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $data -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='FIREATLAS24/1';assemblies=$hashes;frames=$frames.Count;particle_states=($frames.Count*200);sha256=(Get-FileHash $file).Hash.ToLowerInvariant();texture_sha256=(Get-FileHash (Join-Path $root 'assets/imported/Textures/FireParticle.png')).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'atlas-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
Write-Host 'Exported original world-fire atlas: 240 frames / 48000 particle states'
