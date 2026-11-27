[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/explosion24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
# x,y,z,pressure,incendiary,silent. Includes invalid/zero requests rejected by real AddExplosion.
$cases=@(
 @{name='non_positive';requests=@(@(0,65,0,0,0,0),@(0,65,0,-1,0,0));boxes=@()},
 @{name='fixed_anchor_cube';requests=@(@(0,65,0,1,0,1),@(5,65,0,1,0,1),@(4,69,4,1,0,0),@(-4,61,-4,1,0,1),@(9,65,0,1,0,1),@(10,65,0,1,0,0));boxes=@()},
 @{name='silent_overlap';requests=@(@(-17,65,-17,60,0,1),@(-15,65,-16,60,0,1));boxes=@()},
 @{name='mixed_sound_overlap';requests=@(@(0,65,0,60,0,1),@(3,65,0,60,0,0));boxes=@()},
 @{name='separate_batches_existing_debris';requests=@(@(0,65,0,360,0,0),@(12,65,0,360,0,0));boxes=@(@(2,63,-2,2,67,2,9),@(14,63,-2,14,67,2,9))},
 @{name='chain_crosses_anchor';requests=,@(0,65,0,360,0,1);boxes=@(@(1,65,0,1,65,0,105),@(3,65,0,3,65,0,106),@(5,65,0,5,65,0,105),@(8,65,0,8,65,0,9))}
)
$rows=@()
foreach($case in $cases){
 Initialize-ReferenceExplosions
 foreach($b in $blocks|Select-Object -Unique){Set-Field $b 'Random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int](9217-bxor$b.BlockIndex))))}
 $ex.ShowExplosionPressure=$true
 for($cx=-3;$cx-le3;$cx++){for($cz=-3;$cz-le3;$cz++){$null=$exTerrain.AllocateChunk($cx,$cz)}}
 foreach($box in $case.boxes){for($x=$box[0];$x-le$box[3];$x++){for($y=$box[1];$y-le$box[4];$y++){for($z=$box[2];$z-le$box[5];$z++){$exTerrain.SetCellValueFast($x,$y,$z,$box[6])}}}}
 # Existing projectiles must be pushed in every processed batch, including ones outside its field.
 $null=$exProjectiles.AddProjectile(79,(Vec3 .5 65 -.5),(Vec3 1 2 3),(Vec3 3 2 1),$null)
 $initial=Get-ExplosionProjectiles
 foreach($r in $case.requests){$ex.AddExplosion($r[0],$r[1],$r[2],[single]$r[3],[bool]$r[4],[bool]$r[5])}
 $frames=@();$ticks=0
 do {
  $active=(Read-Field $ex 'm_queuedExplosions').Count-gt0
  (Read-Field $exAudio 'm_queuedSounds').Clear()
  $ex.Update([single](1.0/30))
  $pressure=@();$surround=@()
  if($active){
   foreach($pair in (Read-Field $ex 'm_pressureByPoint').ToDictionary().GetEnumerator()){$pressure+=,@($pair.Key.X,$pair.Key.Y,$pair.Key.Z,$pair.Value)}
   foreach($pair in (Read-Field $ex 'm_surroundingPressureByPoint').ToDictionary().GetEnumerator()){$surround+=,@($pair.Key.X,$pair.Key.Y,$pair.Key.Z,$pair.Value.Pressure,$pair.Value.IsIncendiary)}
  }
  $changes=@();foreach($p in (Read-Field $exSub 'm_modifiedCells').Keys){$changes+=,@($p.X,$p.Y,$p.Z,$exTerrain.GetCellValue($p.X,$p.Y,$p.Z))}
  $sound=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;pitch=$_.Pitch;time=$_.Time;volume=$_.Volume}})
  $frames+=,[ordered]@{active=$active;pressures=$pressure;surrounding=$surround;changes=$changes;projectiles=(Get-ExplosionProjectiles);queued=(Get-ExplosionRequests);random=$exRandom.State;sound=$sound}
  $ticks++;if($ticks-gt20){throw 'Unbounded chain in batch reference'}
 }while($active)
 $rows+=,[ordered]@{name=$case.name;requests=$case.requests;boxes=$case.boxes;initial_projectiles=$initial;frames=$frames}
 Write-Host "Exported original explosion queue $($case.name): $($frames.Count) updates"
}
$data=[ordered]@{format='EQ24/1';assemblies=$hashes;scope='Unmodified AddExplosion and Update across batches, actual postprocessing and existing/new projectiles; no projectile ticks, empty bodies/pickables/block callbacks.';cases=$rows}
$json=ConvertTo-Json -InputObject $data -Depth 35 -Compress;$bytes=[Text.Encoding]::UTF8.GetBytes($json)
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'batch.json'),$json)
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'batch.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$zip.Write($bytes,0,$bytes.Length)}finally{$zip.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='EQ24/1';assemblies=$hashes;cases=$rows.Count;updates=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;sha256=(Get-FileHash (Join-Path $OutputDirectory 'batch.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'batch-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
