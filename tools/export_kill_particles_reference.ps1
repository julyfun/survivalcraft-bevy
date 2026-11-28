[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/death24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_health_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Particles($pool){return ,@((Read-Field $pool 'm_particles')|ForEach-Object{[ordered]@{active=$_.IsActive;position=(V $_.Position);velocity=(V $_.Velocity);ttl=$_.TimeToLive;size=$_.Size.X;color=@($_.Color.R,$_.Color.G,$_.Color.B,$_.Color.A);slot=$_.TextureSlot;flip_x=$_.FlipX;flip_y=$_.FlipY}})}
$cases=@(@{size=.5;light=15},@{size=1.3;light=8},@{size=.2;light=0},@{size=0;light=15},@{size=2.9;light=15},@{size=.5;light=15;position=@(-16.5,255.5,-16.5)})
function Draw-Particles($pool){
 $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewDirection' (Vec3 0 0 -1)
 Set-Field $pool 'SubsystemParticles' $clothingParticles;$renderer=$clothingParticles.PrimitivesRenderer;$renderer.Clear();$pool.Draw($camera)
 $out=@();foreach($batch in $renderer.TexturedBatches){for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$out+=,[ordered]@{p=(V $v.Position);uv=@($v.TexCoord.X,$v.TexCoord.Y);color=@($v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)}}}
 return ,$out
}
$results=@()
foreach($case in $cases){
 Setup-Health @{template='Cow';health=1}
 $point=if($case.position){Vec3 $case.position[0] $case.position[1] $case.position[2]}else{Vec3 .5 65.885 .5}
 for($x=-2;$x-le1;$x++){for($z=-2;$z-le1;$z++){if(!$exTerrain.GetChunkAtCoords($x,$z)){$null=$exTerrain.AllocateChunk($x,$z)}}}
 $cell=@([int][Math]::Floor($point.X),[int][Math]::Floor($point.Y),[int][Math]::Floor($point.Z))
 foreach($d in @(@(1,0,0),@(-1,0,0),@(0,1,0),@(0,-1,0),@(0,0,1),@(0,0,-1))){$x=$cell[0]+$d[0];$y=$cell[1]+$d[1];$z=$cell[2]+$d[2];if($y-ge0-and$y-lt256){$exTerrain.SetCellValueFast($x,$y,$z,([int]$case.light-shl10))}}
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]42)
 $pool=[Activator]::CreateInstance($game.GetType('Game.KillParticleSystem'),@($exSub,$point,[single]$case.size));$initial=Particles $pool;$draws=@([ordered]@{frame=-1;particles=$initial;vertices=(Draw-Particles $pool)});$initialRandom=(Read-Field $pool 'm_random').State;$frames=@()
 for($tick=0;$tick-lt150;$tick++){
  $dt=[single]$(if($tick-eq0){-.1}elseif($tick%17-eq0){.2}elseif($tick%19-eq0){0}else{1./30.})
  $done=$pool.Simulate($dt);$frames+=,[ordered]@{dt=$dt;done=$done;particles=(Particles $pool)};if($tick-in@(15,45,75)){$draws+=,[ordered]@{frame=$tick;particles=(Particles $pool);vertices=(Draw-Particles $pool)}}
 }
 $results+=,[ordered]@{size=[single]$case.size;position=(V $point);light=$case.light;initial=$initial;random=$initialRandom;frames=$frames;draws=$draws}
 Write-Host "Executed original KillParticle size $($case.size), light $($case.light)"
}
$hashes['Textures/KillParticle.png']=(Get-FileHash (Join-Path $root 'assets/imported/Textures/KillParticle.png')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='KILL24/1';assemblies=$hashes;scope='Actual unmodified KillParticleSystem constructor and Simulate with original lighting brightness .5, seed42 via default Random counter. Bounds, pause/negative/large dt, flipbook, velocities, flips and one-frame-late retirement. No original GPU framebuffer claim.';cases=$results}
$file=Join-Path $OutputDirectory 'kill.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'kill-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=150*$cases.Count;particle_states=3000*$cases.Count}) -Depth 6))
