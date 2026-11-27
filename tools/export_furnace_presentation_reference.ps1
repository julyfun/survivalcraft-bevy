[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/furnace24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraModels @('Furnace') -ExtraOnly
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$blocks[64].Initialize();$b=$blocks[64];$meshes=Read-Field $b 'm_blockMeshesByData';$variants=@()
foreach($mesh in $meshes){
 $vertices=@();$uv=@();foreach($v in $mesh.Vertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face);$uv+=,@($v.TextureCoordinates.X,$v.TextureCoordinates.Y)}
 $boxes=@();foreach($box in $b.GetCustomCollisionBoxes($null,64)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)}
 $variants+=,[ordered]@{vertices=$vertices;painted_uv=$uv;indices=@($mesh.Indices);boxes=$boxes;transparent_faces=@($false,$false,$false,$false,$false,$false)}
}
$human=New-Blank 'Game.ComponentHumanModel';$creature=New-Blank 'Game.ComponentCreature';$miner=New-Blank 'Game.ComponentMiner'
Set-Property $creature 'ComponentCreatureModel' $human;Set-Property $miner 'ComponentCreature' $creature
$placements=@()
foreach($id in @(64,65)){foreach($data in @(0,1,2,3,15)){foreach($angle in @(0,0.3,0.785398163,1.570796327,2.4,3.141592654,4.71238898)){
 $q=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),[single]$angle));Set-Field $human 'm_eyeRotation' $q
 $forward=$engine.GetType('Engine.Matrix').GetMethod('CreateFromQuaternion').Invoke($null,@($q)).Forward
 foreach($face in 0..5){
  $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]0,[int]0,[int]0,[int]$face))
  $placed=$blocks[$id].GetPlacementValue($null,$miner,($id-bor($data-shl14)),$hit)
  $placements+=,[ordered]@{item=($id-bor($data-shl14));face=$face;forward=@($forward.X,$forward.Y,$forward.Z);value=$placed.Value}
 }
}}}
$hashes['Models/Furnace.bin']=(Get-FileHash (Join-Path $root 'assets/imported/Models/Furnace.bin')).Hash.ToLowerInvariant()
$shape=[ordered]@{format='FP24/1';assemblies=$hashes;id=64;kind='furnace';full_block=0;full_paintable=$false;variants=$variants;placements=$placements}
$shapeJson=ConvertTo-Json -InputObject $shape -Depth 20 -Compress
$runtimeShape=Join-Path $root 'src/data/furnace-shapes24.json'
if(!(Test-Path $runtimeShape)-or[IO.File]::ReadAllText($runtimeShape)-cne$shapeJson){[IO.File]::WriteAllText($runtimeShape,$shapeJson)}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'presentation.json'),$shapeJson)
# Run the unmodified screen-space particle simulation with a CPU-only texture tag.
$cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set')
$cache.Invoke($null,@('Textures/FireParticle',[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))))|Out-Null
$fire=[Activator]::CreateInstance($game.GetType('Game.ScreenSpaceFireRenderer'),@([int]100));$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]9217));Set-Field $fire 'm_random' $rng
$fire.Origin=Vec2 0 40;$fire.CutoffPosition=[single]::NegativeInfinity;$fire.ParticleSize=32;$fire.ParticleSpeed=32;$fire.Width=68;$fire.MinTimeToLive=.5;$fire.MaxTimeToLive=2;$fire.ParticleAnimationPeriod=1.25
$frames=@()
foreach($n in 0..239){
 $rate=if($n-lt180){24}else{0};$dt=[single]$(if($n%17-eq0){.1}else{1./30});$fire.ParticlesPerSecond=$rate;$fire.Update($dt)
 $particles=@();foreach($p in (Read-Field $fire 'm_particles')){$particles+=,[ordered]@{active=$p.Active;position=@($p.Position.X,$p.Position.Y);speed=$p.Speed;slot=$p.TextureSlot;flip_x=$p.FlipX;flip_y=$p.FlipY;animation=$p.AnimationTime;ttl=$p.TimeToLive}}
 $frames+=,[ordered]@{dt=$dt;rate=$rate;generate=(Read-Field $fire 'm_toGenerate');random=$rng.State;particles=$particles}
}
$fireJson=ConvertTo-Json -InputObject ([ordered]@{format='FP24/1';assemblies=$hashes;frames=$frames}) -Depth 20 -Compress
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'fire.json'),$fireJson)
$raw=[Text.Encoding]::UTF8.GetBytes($fireJson);$stream=[IO.File]::Create((Join-Path $OutputDirectory 'fire.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$zip.Write($raw,0,$raw.Length)}finally{$zip.Dispose();$stream.Dispose()}
Write-Host "Exported 4 original furnace meshes, $($placements.Count) placements and $($frames.Count) fire frames"

. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
$aliases=@();$canonical=Get-Content (Join-Path $root 'src/data/creative24.json') -Raw|ConvertFrom-Json
foreach($entry in $canonical.entries){if(($entry.value-band1023)-ne118){continue}
 foreach($laid in @(0,2)){foreach($rot in @(0,65536)){
  $value=[int]$entry.value-bor(($laid-bor$rot)-shl14)
  $a=$blocks[118].GetEggType($value-shr14);$b=$blocks[118].GetEggType([int]$entry.value-shr14)
  if(![object]::ReferenceEquals($a,$b)-or![object]::ReferenceEquals($a.BlockMesh,$b.BlockMesh)){throw 'Egg draw aliases differ'}
  $aliases+=,[ordered]@{value=$value;canonical=[int]$entry.value}
 }}
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'egg-aliases.json'),(ConvertTo-Json -InputObject ([ordered]@{format='FP24/1';assemblies=$hashes;aliases=$aliases;scope='Original EggBlock.GetEggType returns the identical EggType and BlockMesh for canonical, laid and rot bits; unmodified DrawBlock reads only that type mesh and scale.'}) -Depth 15 -Compress))

$checksums=[ordered]@{};foreach($name in @('presentation.json','fire.json.gz','egg-aliases.json')){$checksums[$name]=(Get-FileHash (Join-Path $OutputDirectory $name)).Hash.ToLowerInvariant()}
$manifest=[ordered]@{format='FP24/1';meshes=$variants.Count;placements=$placements.Count;fire_frames=$frames.Count;fire_particle_states=($frames.Count*100);egg_aliases=$aliases.Count;sha256=$checksums}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'presentation-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
