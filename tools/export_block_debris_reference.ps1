[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/blockdebris24'),[switch]$SetupOnly)
$debrisSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_on_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
$lighting=$game.GetType('Game.LightingManager');$lighting.GetMethod('CalculateLightingTables',$sf).Invoke($null,@())|Out-Null
function Snapshot-Debris($pool){
 $result=@();foreach($p in (Read-Field $pool 'm_particles')){$result+=,[ordered]@{active=$p.IsActive;position=(V $p.Position);velocity=(V $p.Velocity);ttl=$p.TimeToLive;size=$p.Size.X;color=@([int]$p.Color.R,[int]$p.Color.G,[int]$p.Color.B,[int]$p.Color.A);slot=$p.TextureSlot}}
 return ,$result
}
function Setup-Debris($case){
 Setup-OnFire @{duration=0;cells=@();health=$false}
 $project=Read-Field $exSub 'm_project';$texture=New-ObjectOf 'Game.SubsystemBlocksTexture';Set-Field $texture 'm_project' $project
 Set-Property $texture 'BlocksTexture' ([Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D')))
 (Read-Field $project 'm_subsystems').Add($texture)
 for($cx=-2;$cx-le1;$cx++){for($cz=-2;$cz-le1;$cz++){if(!$exTerrain.GetChunkAtCoords($cx,$cz)){$null=$exTerrain.AllocateChunk($cx,$cz)}}}
 foreach($b in $case.boxes){for($x=$b[0];$x-le$b[3];$x++){for($y=$b[1];$y-le$b[4];$y++){for($z=$b[2];$z-le$b[5];$z++){$exTerrain.SetCellValueFast($x,$y,$z,[int]$b[6])}}}}
 $position=if($case.position){$case.position}else{@(0.5,65.5,0.5)};$script:debrisPosition=Vec3 $position[0] $position[1] $position[2]
 $origin=@([int][Math]::Floor($debrisPosition.X),[int][Math]::Floor($debrisPosition.Y),[int][Math]::Floor($debrisPosition.Z));$i=0
 foreach($d in @(@(1,0,0),@(-1,0,0),@(0,1,0),@(0,-1,0),@(0,0,1),@(0,0,-1))){$x=$origin[0]+$d[0];$y=$origin[1]+$d[1];$z=$origin[2]+$d[2];if($y-ge0-and$y-lt256){$v=$exTerrain.GetCellValue($x,$y,$z);$exTerrain.SetCellValueFast($x,$y,$z,($v-bor([int]$case.lights[$i]-shl10)))};$i++}
 if($case.center_light){$exTerrain.SetCellValueFast($origin[0],$origin[1],$origin[2],([int]$case.center_light-shl10))}
}
if($debrisSetupOnly){return}
$scenes=@(
 @{name='open';boxes=@()},
 @{name='floor';boxes=,@(-4,64,-4,4,64,4,3)},
 @{name='wall';boxes=@(@(-4,64,-4,4,64,4,3),@(1,65,-4,1,68,4,3))},
 @{name='corner';boxes=@(@(-4,64,-4,4,64,4,3),@(1,65,-4,1,68,4,3),@(-4,65,1,4,68,1,3))},
 @{name='leaves-pass-through';boxes=,@(1,64,-4,1,68,4,12)},
 @{name='mimosa-pass-through';boxes=,@(1,64,-4,1,68,4,256)},
 @{name='slab';boxes=,@(-4,64,-4,4,64,4,52)},
 @{name='stairs';boxes=,@(-4,64,-4,4,64,4,49)},
 @{name='inside-solid';boxes=,@(0,65,0,0,65,0,3)},
 @{name='negative-chunk';position=@(-16.5,65.5,-16.5);boxes=,@(-20,64,-20,-12,64,-12,3)},
 @{name='height-boundary';position=@(0.5,255.5,0.5);boxes=,@(-4,254,-4,4,254,4,3)}
)
$cases=@();foreach($scene in $scenes){$cases+=,[ordered]@{name=$scene.name;position=$scene.position;boxes=$scene.boxes;strength=[single]1;scale=[single]1;color=@(255,255,255,255);slot=42;seed=42;lights=@(15,15,15,15,15,15)}}
foreach($strength in @(0,0.019,0.02,0.35,0.75,1.25,1.5,2.5)){$cases+=,[ordered]@{name="strength-$strength";position=@(0.5,65.5,0.5);boxes=@();strength=[single]$strength;scale=[single]0.7;color=@(255,128,17,0);slot=255;seed=-9217;lights=@(0,2,4,6,8,10)}}
foreach($light in @(0,1,7,14,15)){$cases+=,[ordered]@{name="light-$light";position=@(0.5,65.5,0.5);boxes=@();strength=[single]1;scale=[single]1;color=@(63,127,255,64);slot=16;seed=0;lights=@($light,$light,$light,$light,$light,$light);center_light=15}}
$cases+=,[ordered]@{name='zero-scale';position=@(0.5,65.5,0.5);boxes=@();strength=[single]1;scale=[single]0;color=@(255,255,255,255);slot=0;seed=1;lights=@(15,15,15,15,15,15)}
$output=@();$savedFrames=@(0,1,2,3,5,10,20,40,60,90,120,160,199)
foreach($case in $cases){
 Setup-Debris $case
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]$case.seed)
 $color=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@([int]$case.color[0],[int]$case.color[1],[int]$case.color[2],[int]$case.color[3]))
 $pool=[Activator]::CreateInstance($game.GetType('Game.BlockDebrisParticleSystem'),@($exSub,$debrisPosition,[single]$case.strength,[single]$case.scale,$color,[int]$case.slot))
 $initial=Snapshot-Debris $pool;$random=(Read-Field $pool 'm_random').State;$frames=@()
 for($tick=0;$tick-lt200;$tick++){$dt=[single]$(if($tick-eq0){-0.1}elseif($tick%17-eq0){0.2}elseif($tick%19-eq0){0}else{1./30});$finished=$pool.Simulate($dt);$frames+=,[ordered]@{tick=$tick;dt=$dt;finished=$finished;particles=$(if($tick-in$savedFrames){Snapshot-Debris $pool}else{$null})}}
 $maxLight=($case.lights|Measure-Object -Maximum).Maximum
 $output+=,[ordered]@{input=$case;position=(V $debrisPosition);light_intensity=$lighting.GetField('LightIntensityByLightValue',$sf).GetValue($null)[[int]$maxLight];initial=$initial;random=$random;frames=$frames}
 Write-Host "Captured original block debris $($case.name) count=$($initial.Count)"
}
$doc=[ordered]@{format='BLOCKDEBRIS24/1';assemblies=$hashes;scope='Actual unmodified BlockDebrisParticleSystem constructor, Simulate and original terrain rays. Controlled default Random counter, brightness .5, six neighbor light values, input color/scale/strength/slot and sparse particle snapshots over 200 real simulation steps. No method replacement or GPU output.';cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 26 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=200*$cases.Count}) -Depth 10))
