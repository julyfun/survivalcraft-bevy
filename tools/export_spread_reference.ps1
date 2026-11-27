# Execute original terrain notifications and fluid updates, without replacing methods.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/spread24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -Shapes -SetupOnly
$blocks[18].Initialize();$blocks[92].Initialize()
Add-Type -IgnoreWarnings -ReferencedAssemblies @($game.Location,$engine.Location) -TypeDefinition @'
using System;
public static class SpreadSnapshot {
 public static byte[] Capture(Game.Terrain t,int ox) {
  int[] cells=new int[33*25*12]; int i=0;
  for(int z=-12;z<=12;z++)for(int x=ox-12;x<=ox+20;x++)for(int y=62;y<=73;y++)cells[i++]=t.GetCellValue(x,y,z);
  byte[] bytes=new byte[cells.Length*4];Buffer.BlockCopy(cells,0,bytes,0,bytes.Length);return bytes;
 }
}
'@
function Get-Queue($behavior) {
 $dictionary=$game.GetType('Game.SubsystemFluidBlockBehavior').GetField('m_toUpdate',$flags).GetValue($behavior)
 $out=@();foreach($p in $dictionary.Keys){$out+=,@($p.X,$p.Y,$p.Z)};return ,$out
}
function Snapshot-Frame([int]$tick,[double]$clock) {
 $raw=[SpreadSnapshot]::Capture($terrain,$offset);$memory=[IO.MemoryStream]::new();$gzip=[IO.Compression.GZipStream]::new($memory,[IO.Compression.CompressionLevel]::SmallestSize,$true);$gzip.Write($raw);$gzip.Dispose();$encoded=[Convert]::ToBase64String($memory.ToArray());$memory.Dispose()
 return [ordered]@{tick=$tick;time=$clock;cells_gzip=$encoded;water_pending=(Get-Queue $water);magma_pending=(Get-Queue $magma);drops=@($pickables.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=@($_.Position.X,$_.Position.Y,$_.Position.Z)}})}
}
$cases=@(
 @{name='water_flat';ticks=240;sources=,@(0,65,0,18)},
 @{name='water_fall';ticks=240;sources=,@(0,69,0,18)},
 @{name='water_remove_source';ticks=300;sources=,@(0,65,0,18);actions=,@(90,0,65,0,0)},
 @{name='water_two_sources';ticks=240;sources=@(@(0,65,0,18),@(2,65,0,18))},
 @{name='water_three_sources';ticks=240;sources=@(@(0,65,0,18),@(2,65,0,18),@(1,65,1,18))},
 @{name='magma_flat';ticks=360;sources=,@(0,65,0,92)},
 @{name='magma_fall';ticks=360;sources=,@(0,68,0,92)},
 @{name='magma_no_source_generation';ticks=360;sources=@(@(0,65,0,92),@(2,65,0,92))},
 @{name='nearest_hole';ticks=240;sources=,@(0,65,0,18);boxes=,@(4,64,0,4,64,0,0)},
 @{name='equal_holes';ticks=240;sources=,@(0,65,0,18);boxes=@(@(4,64,0,4,64,0,0),@(-4,64,0,-4,64,0,0))},
 @{name='wall_and_slab';ticks=240;sources=,@(0,65,0,18);boxes=@(@(1,65,-2,1,66,2,3),@(-1,65,0,-1,65,0,52))},
 @{name='water_on_magma';ticks=240;sources=@(@(0,65,0,92),@(0,66,0,18))},
 @{name='magma_on_water';ticks=360;sources=@(@(0,65,0,18),@(0,66,0,92))},
 @{name='side_mix';ticks=240;sources=@(@(0,65,0,18),@(1,65,0,92))},
 @{name='negative_boundary';ticks=240;offset=-17;sources=,@(0,65,0,18)},
 @{name='positive_boundary';ticks=240;offset=15;sources=,@(0,65,0,18)},
 @{name='orphan_level';ticks=120;sources=,@(0,65,0,(18 -bor (3 -shl 14)))},
 @{name='weak_level_fall';ticks=240;sources=@(@(0,68,0,18),@(0,67,0,(18 -bor (7 -shl 14))))},
 @{name='open_wall_later';ticks=240;sources=,@(0,65,0,18);boxes=,@(1,65,-3,1,65,3,3);actions=,@(90,1,65,0,0)}
)
$dt=[single](1./30.);$output=@()
foreach($case in $cases) {
 $offset=[int]$case.offset
 $terrain=New-ObjectOf 'Game.Terrain'
 for($cx=[int][Math]::Floor(($offset-16)/16.);$cx -le [int][Math]::Floor(($offset+31)/16.);$cx++){for($cz=-1;$cz -le 0;$cz++){
  $chunk=$terrain.AllocateChunk($cx,$cz);for($x=0;$x -lt 16;$x++){for($z=0;$z -lt 16;$z++){for($y=60;$y -le 64;$y++){$chunk.SetCellValueFast($x,$y,$z,3)}}}
 }}
 $sub=New-ObjectOf 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 $updater=New-Blank 'Game.TerrainUpdater';Set-Field $updater 'm_terrain' $terrain;Set-Property $sub 'TerrainUpdater' $updater
 $behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$behaviorType=$game.GetType('Game.SubsystemBlockBehavior');$empty=[Array]::CreateInstance($behaviorType,0);$all=[Array]::CreateInstance($behaviorType.MakeArrayType(),1024)
 for($i=0;$i -lt 1024;$i++){$all[$i]=$empty};Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $sub 'm_subsystemBlockBehaviors' $behaviors
 $views=New-ObjectOf 'Game.SubsystemGameWidgets';Set-Field $sub 'm_subsystemViews' $views
 $pickables=New-ObjectOf 'Game.SubsystemPickables';Set-Field $pickables 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo');Set-Field $sub 'm_subsystemPickables' $pickables
 $time=New-Blank 'Game.SubsystemTime';$audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $time;$ambient=New-Blank 'Game.SubsystemAmbientSounds'
 $water=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';$magma=New-ObjectOf 'Game.SubsystemMagmaBlockBehavior'
 foreach($b in @($water,$magma)){Set-Property $b 'SubsystemTerrain' $sub;Set-Property $b 'SubsystemTime' $time;Set-Property $b 'SubsystemAudio' $audio;Set-Property $b 'SubsystemAmbientSounds' $ambient}
 $fire=New-ObjectOf 'Game.SubsystemFireBlockBehavior';Set-Property $fire 'SubsystemTerrain' $sub;Set-Field $magma 'm_subsystemFireBlockBehavior' $fire
 $all[18]=[Array]::CreateInstance($behaviorType,1);$all[18][0]=$water;$all[92]=[Array]::CreateInstance($behaviorType,1);$all[92][0]=$magma
 foreach($box in $case.boxes){for($x=$box[0];$x -le $box[3];$x++){for($y=$box[1];$y -le $box[4];$y++){for($z=$box[2];$z -le $box[5];$z++){$terrain.SetCellValueFast($x+$offset,$y,$z,$box[6])}}}}
 foreach($p in $case.sources){$sub.ChangeCell([int]($p[0]+$offset),[int]$p[1],[int]$p[2],[int]$p[3])};$sub.ProcessModifiedCells()
 $frames=@((Snapshot-Frame 0 0.));$clock=[double]0
 for($tick=1;$tick -le $case.ticks;$tick++) {
  $clock+=[double]$dt;Set-Field $time 'm_gameTime' $clock;Set-Field $time 'm_gameTimeDelta' $dt
  $edited=$false;foreach($a in $case.actions){if($a[0] -eq $tick){$sub.ChangeCell([int]($a[1]+$offset),[int]$a[2],[int]$a[3],[int]$a[4]);$edited=$true}};$sub.ProcessModifiedCells()
  try{$water.Update($dt);$magma.Update($dt)}catch{throw "$($case.name) tick $tick : $($_.Exception.ToString())"}
  if($edited -or $time.PeriodicGameTimeEvent(.25,0.)){$frames+=,(Snapshot-Frame $tick $clock)}
 }
 $output+=,[ordered]@{name=$case.name;ticks=$case.ticks;offset=$offset;bounds=@(($offset-12),62,-12,($offset+20),73,12);sources=$case.sources;boxes=@($case.boxes|Where-Object{$null -ne $_});actions=@($case.actions|Where-Object{$null -ne $_});frames=$frames}
 Write-Host "Exported original spreading $($case.name) ($($frames.Count) snapshots)"
}
$blockers=@();for($i=0;$i -lt 1024;$i++){$blockers+=[bool]$blocks[$i].IsFluidBlocker}
$hashes['BlocksData.txt']=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root 'assets/imported/BlocksData.txt')))).ToLowerInvariant()
$result=[ordered]@{format='FS24/1';version='2.4.40.8';assemblies=$hashes;dt=$dt;scope='Unmodified SubsystemTerrain.ChangeCell/DestroyCell/ProcessModifiedCells and Water/Magma.Update/SpreadFluid, actual fluid callbacks, water then magma order. CPU snapshot bridge only reads cells. Empty view/listener lists omit particles/audio. Non-fluid behavior callbacks, fire simulation and water-family plant callbacks outside this corpus.';fluid_blockers=$blockers;cases=$output}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40))
$manifest=[ordered]@{format='FS24/1';cases=$output.Count;snapshots=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;assemblies=$hashes;sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json')))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
