[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/blockdebris24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_block_debris_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$output=@()
foreach($direction in @(@(0,0,-1),@(0.6,0.2,0.8),@(0,1,0),@(0,-1,0))){foreach($steps in @(0,45)){
 Setup-Debris @{position=@(0.5,65.5,0.5);boxes=@();lights=@(15,15,15,15,15,15)}
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]42)
 $color=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@([int]255,[int]128,[int]17,[int]123))
 $pool=[Activator]::CreateInstance($game.GetType('Game.BlockDebrisParticleSystem'),@($exSub,$debrisPosition,[single]1,[single]0.8,$color,[int]42))
 for($i=0;$i-lt$steps;$i++){$null=$pool.Simulate([single](1./30))}
 $particles=New-ObjectOf 'Game.SubsystemParticles';$pool.SubsystemParticles=$particles
 $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewDirection' (Vec3 $direction[0] $direction[1] $direction[2])
 $pool.Draw($camera)
 $batches=@();foreach($batch in (Read-Field $particles.PrimitivesRenderer 'm_allBatches')){
  if($batch.TriangleVertices.Count-eq0){continue};$vertices=@();$indices=@()
  for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$vertices+=,[ordered]@{p=(V $v.Position);uv=@($v.TexCoord.X,$v.TexCoord.Y);color=@([int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}}
  for($i=0;$i-lt$batch.TriangleIndices.Count;$i++){$indices+=,[int]$batch.TriangleIndices.Array[$i]}
  $batches+=,[ordered]@{layer=$batch.Layer;depth_write=$batch.DepthStencilState.DepthBufferWriteEnable;source_blend=[int]$batch.BlendState.ColorSourceBlend;destination_blend=[int]$batch.BlendState.ColorDestinationBlend;vertices=$vertices;indices=$indices}
 }
 $output+=,[ordered]@{direction=$direction;steps=$steps;particles=(Snapshot-Debris $pool);batches=$batches}
}}
$doc=[ordered]@{format='BLOCKDEBRIS-DRAW24/1';assemblies=$hashes;scope='Actual inherited ParticleSystem.Draw for ordinary block debris, including vertical/oblique billboard bases, 32x32 quadrant UVs, initial/faded byte colors, original premultiplied blend and depth write. Managed buffers only; no GPU flush or method patches.';samples=$output}
$file=Join-Path $OutputDirectory 'draw.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 26 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
