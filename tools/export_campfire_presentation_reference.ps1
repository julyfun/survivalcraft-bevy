[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/campfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraModels @('Campfire') -ExtraOnly
function V($v){return ,@($v.X,$v.Y,$v.Z)}
$b=$blocks[209];$b.Initialize();$meshes=Read-Field $b 'm_meshesByData';$variants=@()
for($data=0;$data-lt16;$data++){
 $mesh=$meshes[$data];$vertices=@();$uv=@();foreach($v in $mesh.Vertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face);$uv+=,@($v.TextureCoordinates.X,$v.TextureCoordinates.Y)}
 $value=209-bor($data-shl14);$boxes=@();foreach($box in $b.GetCustomCollisionBoxes($null,$value)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)}
 $faces=@();foreach($face in 0..5){$faces+=,$b.IsFaceTransparent($null,$face,$value)}
 $hit=New-ObjectOf 'Game.TerrainRaycastResult';$placement=$b.GetPlacementValue($null,$null,$value,$hit)
 $variants+=,[ordered]@{vertices=$vertices;painted_uv=$uv;indices=@($mesh.Indices);boxes=$boxes;transparent_faces=$faces;light=$b.GetEmittedLightAmount($value);heat=$b.GetHeat($value);avoid=$b.ShouldAvoid($value);placement=$placement.Value}
}
$hashes['Models/Campfire.bin']=(Get-FileHash (Join-Path $root 'assets/imported/Models/Campfire.bin')).Hash.ToLowerInvariant()
$shape=[ordered]@{format='CAMPFIRESHAPE24/1';assemblies=$hashes;id=209;kind='campfire';full_block=0;full_paintable=$false;variants=$variants}
$json=ConvertTo-Json -InputObject $shape -Depth 20 -Compress;[IO.File]::WriteAllText((Join-Path $OutputDirectory 'presentation.json'),$json)
$dest=Join-Path $root 'src/data/campfire-shapes24.json';if(!(Test-Path $dest)-or[IO.File]::ReadAllText($dest)-cne$json){[IO.File]::WriteAllText($dest,$json)}
$cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$cache.Invoke($null,@('Textures/FireParticle',[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))))|Out-Null
$cases=@();foreach($size in @([single]0.2,[single]0.26,[single]0.5)){
 $pool=[Activator]::CreateInstance($game.GetType('Game.FireParticleSystem'),@((Vec3 .5 65.15 .5),$size,[single]256));$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $pool 'm_random' $rng;$frames=@()
 for($i=0;$i-lt240;$i++){
  $visible=($i-ge20-and($i-lt70-or$i-ge110));$stopped=($i-ge180);$dt=[single]$(if($i%17-eq0){.1}else{1./30});$pool.IsStopped=$stopped;Set-Field $pool 'm_visible' $visible;$finished=$pool.Simulate($dt)
  $particles=@();foreach($p in (Read-Field $pool 'm_particles')){$particles+=,[ordered]@{active=$p.IsActive;position=(V $p.Position);size=$p.Size.X;time=$p.Time;ttl=$p.TimeToLive;speed=$p.Speed;slot=$p.TextureSlot;flip_x=$p.FlipX;flip_y=$p.FlipY}}
  $frames+=,[ordered]@{dt=$dt;visible=$visible;stopped=$stopped;finished=$finished;age=(Read-Field $pool 'm_age');generate=(Read-Field $pool 'm_toGenerate');random=$rng.State;particles=$particles}
 }
 $cases+=,[ordered]@{size=$size;position=@(.5,[single]65.15,.5);frames=$frames}
}
$file=Join-Path $OutputDirectory 'particles.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='CAMPFIREPART24/1';assemblies=$hashes;scope='Actual FireParticleSystem.Simulate with explicit previous-draw visibility; three sizes including two-second hidden startup and stopped drain';cases=$cases}) -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'presentation-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;shape_sha256=(Get-FileHash (Join-Path $OutputDirectory 'presentation.json')).Hash.ToLowerInvariant();particles_sha256=(Get-FileHash $file).Hash.ToLowerInvariant();variants=16;frames=720;particle_states=7200}) -Depth 10))
Write-Host 'Exported original 16 campfire shapes and 7200 FireParticleSystem states'
