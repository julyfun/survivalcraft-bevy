[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/worldfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
$lighting=$game.GetType('Game.LightingManager');$lighting.GetMethod('CalculateLightingTables',$sf).Invoke($null,@())|Out-Null
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Particles($pool){$result=@();foreach($p in (Read-Field $pool 'm_particles')){$result+=,[ordered]@{active=$p.IsActive;position=(V $p.Position);velocity=(V $p.Velocity);ttl=$p.TimeToLive;size=$p.Size.X;color=@($p.Color.R,$p.Color.G,$p.Color.B,$p.Color.A);slot=$p.TextureSlot}};return ,$result}
$cases=@(
 @{name='empty_sky';boxes=@();light=15},
 @{name='dark';boxes=@();light=0},
 @{name='floor';boxes=,@(-4,64,-4,4,64,4,3);light=15},
 @{name='wall';boxes=@(@(-4,64,-4,4,64,4,3),@(1,65,-4,1,68,4,3));light=15},
 @{name='corner';boxes=@(@(-4,64,-4,4,64,4,3),@(1,65,-4,1,68,4,3),@(-4,65,1,4,68,1,3));light=8},
 @{name='leaves_collide';boxes=,@(1,64,-4,1,68,4,12);light=15},
 @{name='slab';boxes=,@(-4,64,-4,4,64,4,52);light=15},
 @{name='inside';boxes=,@(0,65,0,0,65,0,3);light=15},
 @{name='negative_chunk';position=@(-16.5,65.5,-16.5);boxes=,@(-20,64,-20,-12,64,-12,3);light=15},
 @{name='height_boundary';position=@(.5,255.5,.5);boxes=,@(-4,254,-4,4,254,4,3);light=15}
)
$output=@()
foreach($case in $cases){
 Setup-Fire
 for($cx=-2;$cx-le1;$cx++){for($cz=-2;$cz-le1;$cz++){if(!$exTerrain.GetChunkAtCoords($cx,$cz)){$null=$exTerrain.AllocateChunk($cx,$cz)}}}
 foreach($b in $case.boxes){for($x=$b[0];$x-le$b[3];$x++){for($y=$b[1];$y-le$b[4];$y++){for($z=$b[2];$z-le$b[5];$z++){$exTerrain.SetCellValueFast($x,$y,$z,[int]$b[6])}}}}
 $pos=if($case.ContainsKey('position')){Vec3 $case.position[0] $case.position[1] $case.position[2]}else{Vec3 .5 65.5 .5}
 $origin=@([int][Math]::Floor($pos.X),[int][Math]::Floor($pos.Y),[int][Math]::Floor($pos.Z))
 foreach($d in @(@(1,0,0),@(-1,0,0),@(0,1,0),@(0,-1,0),@(0,0,1),@(0,0,-1))){$x=$origin[0]+$d[0];$y=$origin[1]+$d[1];$z=$origin[2]+$d[2];if($y-ge0-and$y-lt256){$v=$exTerrain.GetCellValue($x,$y,$z);$exTerrain.SetCellValueFast($x,$y,$z,($v-bor($case.light-shl10)))}}
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]42)
 $pool=[Activator]::CreateInstance($game.GetType('Game.BurntDebrisParticleSystem'),@($exSub,$pos));$initial=Particles $pool;$random=(Read-Field $pool 'm_random').State;$frames=@()
 for($tick=0;$tick-lt100;$tick++){$dt=[single]$(if($tick-eq0){-.1}elseif($tick%17-eq0){.2}elseif($tick%19-eq0){0}else{1./30});$finished=$pool.Simulate($dt);$frames+=,[ordered]@{tick=$tick;dt=$dt;finished=$finished;particles=(Particles $pool)}}
 $output+=,[ordered]@{name=$case.name;position=(V $pos);light=$case.light;initial_color=$initial[0].color;boxes=$case.boxes;initial=$initial;random=$random;frames=$frames}
 Write-Host "Exported original BurntDebris $($case.name)"
}
$doc=[ordered]@{format='BURNTDEBRIS24/1';assemblies=$hashes;scope='Actual constructor (Random default counter seeded 42), original lighting table brightness .5, Simulate and terrain rays including slabs. No methods patched, no GPU/audio output.';cases=$output}
$file=Join-Path $OutputDirectory 'debris.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'debris-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=1000;particle_states=15000}) -Depth 10))
