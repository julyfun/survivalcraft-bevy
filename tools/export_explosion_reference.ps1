[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/explosion24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
$metadata=@()
foreach($i in 0..1023){$b=$blocks[$i]
 $pressure=@();foreach($d in 0..15){$pressure+=,$b.GetExplosionPressure($i-bor($d-shl14))}
 $metadata+=,[ordered]@{id=$i;class=$b.GetType().Name;behaviors=$b.Behaviors;keg=($game.GetType('Game.GunpowderKegBlock').IsInstanceOfType($b));detonator=($game.GetType('Game.DetonatorBlock').IsInstanceOfType($b));resilience=$b.ExplosionResilience;keeps=$b.ExplosionKeepsPickables;pressure=$pressure;incendiary=$b.GetExplosionIncendiary($i);fire_duration=$b.FireDuration;collidable=$b.IsCollidable;fluid=($game.GetType('Game.FluidBlock').IsInstanceOfType($b));drop_method=$b.GetType().GetMethod('GetDropValues').DeclaringType.Name;drop_id=$b.DefaultDropContent;drop_count=$b.DefaultDropCount;xp_count=$b.DefaultExperienceCount;required_tool=$b.RequiredToolLevel;debris=$b.DestructionDebrisScale}
}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$meta=[ordered]@{format='EX24/1';assemblies=$hashes;blocks=$metadata}
[IO.File]::WriteAllText((Join-Path $root 'src/data/explosion-properties24.json'),(ConvertTo-Json -InputObject $meta -Depth 12 -Compress))
Initialize-ReferenceExplosions
$script:exStates=@();$cases=@(
 @{name='air_60';center=@(0,65,0);pressure=60;boxes=@()},
 @{name='air_360';center=@(0,65,0);pressure=360;boxes=@()},
 @{name='air_2160';center=@(0,65,0);pressure=2160;boxes=@()},
 @{name='stone_floor_60';center=@(0,65,0);pressure=60;boxes=,@(-12,61,-12,12,64,12,3)},
 @{name='stone_floor_360';center=@(0,65,0);pressure=360;boxes=,@(-12,61,-12,12,64,12,3)},
 @{name='stone_floor_2160';center=@(0,65,0);pressure=2160;boxes=,@(-12,61,-12,12,64,12,3)},
 @{name='wood_wall';center=@(0,65,0);pressure=360;boxes=,@(2,60,-6,2,71,6,9)},
 @{name='bedrock_wall';center=@(0,65,0);pressure=360;boxes=,@(2,60,-6,2,71,6,1)},
 @{name='glass_wall';center=@(0,65,0);pressure=60;boxes=,@(2,60,-6,2,71,6,15)},
 @{name='water_wall';center=@(0,65,0);pressure=360;boxes=,@(2,60,-6,2,71,6,18)},
 @{name='two_walls';center=@(0,65,0);pressure=360;boxes=@(@(2,60,-6,2,71,6,3),@(-2,60,-6,-2,71,6,3))},
 @{name='furnace_origin';center=@(0,65,0);pressure=60;boxes=@(@(-2,65,-2,2,65,2,3),@(0,65,0,0,65,0,64))},
 @{name='negative_boundary';center=@(-17,65,-17);pressure=360;boxes=,@(-22,63,-22,-12,64,-12,3)},
 @{name='high_y';center=@(0,254,0);pressure=60;boxes=,@(-3,252,-3,3,253,3,3)},
 @{name='chain_small';center=@(0,65,0);pressure=360;boxes=@(@(1,65,0,1,65,0,105),@(3,65,0,3,65,0,106))}
)
foreach($id in @(6,8,12,13,19,24,27,52,61,64,92,94,97,98,129,131,133,139,173,174,204,208,224,237,244,258)){
 $data=if($id-eq204){2}elseif($id-eq174){7}elseif($id-eq133){2047}elseif($id-eq52){62}elseif($id-eq131){0}else{0}
 $value=$id-bor($data-shl14)
 $cases+=@{name="material_$id";center=@(0,65,0);pressure=360;boxes=,@(1,63,-2,3,67,2,$value)}
}
$cases+=@{name='incendiary_wood';center=@(0,65,0);pressure=300;incendiary=$true;boxes=,@(2,63,-2,2,67,2,9)}
$simulate=$ex.GetType().GetMethod('SimulateExplosion',$flags);$surroundType=$ex.GetType().GetNestedType('SurroundingPressurePoint',[Reflection.BindingFlags]::NonPublic)
foreach($case in $cases){
 Initialize-ReferenceExplosions
 foreach($b in $blocks|Select-Object -Unique){$f=$game.GetType('Game.Block').GetField('Random',$flags);$f.SetValue($b,[Activator]::CreateInstance($game.GetType('Game.Random'),@([int](9217-bxor$b.BlockIndex))))}
 foreach($b in $blocks|Select-Object -Unique){$leafType=$b.GetType();while($leafType){$leafField=$leafType.GetField('m_random',$flags);if($leafField){$leafField.SetValue($b,[Activator]::CreateInstance($game.GetType('Game.Random'),@([int](31337-bxor$b.BlockIndex))));break};$leafType=$leafType.BaseType}}
 $center=$case.center
 for($cx=-3;$cx-le2;$cx++){for($cz=-3;$cz-le2;$cz++){$null=$exTerrain.AllocateChunk($cx,$cz)}}
 foreach($box in $case.boxes){for($x=$box[0];$x-le$box[3];$x++){for($y=$box[1];$y-le$box[4];$y++){for($z=$box[2];$z-le$box[5];$z++){$exTerrain.SetCellValueFast($x,$y,$z,$box[6])}}}}
 Set-Field $ex 'm_pressureByPoint' (New-Pressure ([single]) $center[0] $center[1] $center[2] ([single]0))
 Set-Field $ex 'm_surroundingPressureByPoint' (New-Pressure $surroundType $center[0] $center[1] $center[2] ([Activator]::CreateInstance($surroundType)))
 try{$simulate.Invoke($ex,@([int]$center[0],[int]$center[1],[int]$center[2],[single]$case.pressure,[bool]$case.incendiary))|Out-Null}catch{throw "$($case.name) $($_.Exception.GetBaseException())"}
 $pressure=@();foreach($pair in (Read-Field $ex 'm_pressureByPoint').ToDictionary().GetEnumerator()){$pressure+=,@($pair.Key.X,$pair.Key.Y,$pair.Key.Z,$pair.Value)}
 $surround=@();foreach($pair in (Read-Field $ex 'm_surroundingPressureByPoint').ToDictionary().GetEnumerator()){$surround+=,@($pair.Key.X,$pair.Key.Y,$pair.Key.Z,$pair.Value.Pressure,$pair.Value.IsIncendiary)}
 $changes=@();foreach($point in (Read-Field $exSub 'm_modifiedCells').Keys){$changes+=,@($point.X,$point.Y,$point.Z,$exTerrain.GetCellValue($point.X,$point.Y,$point.Z))}
 $projectiles=@($exProjectiles.Projectiles|ForEach-Object{[ordered]@{value=$_.Value;position=@($_.Position.X,$_.Position.Y,$_.Position.Z);velocity=@($_.Velocity.X,$_.Velocity.Y,$_.Velocity.Z);angular=@($_.AngularVelocity.X,$_.AngularVelocity.Y,$_.AngularVelocity.Z);stop=[int]$_.ProjectileStoppedAction;incendiary=$_.IsIncendiary;trail=($null-ne$_.TrailParticleSystem);trail_data=$(if($_.TrailParticleSystem){@((Read-Field $_.TrailParticleSystem 'm_size'),(Read-Field $_.TrailParticleSystem 'm_maxDuration'))}else{$null})}})
 $queued=@((Read-Field $ex 'm_queuedExplosions')|ForEach-Object{[ordered]@{cell=@($_.X,$_.Y,$_.Z);pressure=$_.Pressure;incendiary=$_.IsIncendiary}})
 $impulses=@();$method=$ex.GetType().GetMethods($flags)|Where-Object{$_.Name-eq'CalculateImpulseAndDamage'-and$_.GetParameters().Count-eq5}
 foreach($offset in @(@(0,0,0),@(2,0,0),@(0,2,0),@(0,0,-4),@(-3,1,2))){foreach($mass in @(20,60,70,350)){
  $pos=Vec3 ($center[0]+.5+$offset[0]) ($center[1]+.5+$offset[1]) ($center[2]+.5+$offset[2]);$args=[object[]]@($pos,[single]$mass,$null,(Vec3 0 0 0),[single]0);$method.Invoke($ex,$args)|Out-Null
  $impulses+=,[ordered]@{position=@($pos.X,$pos.Y,$pos.Z);mass=$mass;impulse=@($args[3].X,$args[3].Y,$args[3].Z);damage=$args[4]}
 }}
 $preRandom=$exRandom.State
 try{$ex.GetType().GetMethod('PostprocessExplosions',$flags).Invoke($ex,@($true))|Out-Null}catch{throw "$($case.name) postprocess $($_.Exception.GetBaseException())"}
 $postChanges=@();foreach($point in (Read-Field $exSub 'm_modifiedCells').Keys){$postChanges+=,@($point.X,$point.Y,$point.Z,$exTerrain.GetCellValue($point.X,$point.Y,$point.Z))}
 $fire=@();foreach($f in (Read-Field $exFire 'm_fireData').Values){$fire+=,@($f.Point.X,$f.Point.Y,$f.Point.Z,$f.FireExpandability)}
 $particleMap=Read-Field $exParticles 'm_particlesByPoint';$particles=$null
 if($particleMap.Count-lt2000){$particles=@();foreach($p in $particleMap.GetEnumerator()){$particles+=,@($p.Key.X,$p.Key.Y,$p.Key.Z,$p.Value.Strength)}}
 $sound=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;pitch=$_.Pitch;time=$_.Time;volume=$_.Volume}})
 $post=[ordered]@{random=$exRandom.State;changes=$postChanges;fires=$fire;particles=$particles;sound=$sound;listener=@(17,73,-11)}
 $dropRandom=@();foreach($b in $blocks|Select-Object -Unique){
  $leafType=$b.GetType();$leafField=$null;while($leafType){$leafField=$leafType.GetField('m_random',$flags);if($leafField){break};$leafType=$leafType.BaseType}
  $dropRandom+=,@($b.BlockIndex,(Read-Field $b 'Random').State,$(if($leafField){$leafField.GetValue($b).State}else{0}))
 }
 $exStates+=,[ordered]@{name=$case.name;center=$center;pressure=$case.pressure;incendiary=[bool]$case.incendiary;boxes=$case.boxes;pressures=$pressure;surrounding=$surround;changes=$changes;projectiles=$projectiles;queued=$queued;impulses=$impulses;random=$preRandom;post=$post;drop_random=$dropRandom}
 Write-Host "Exported original explosion $($case.name): $($pressure.Count) pressure cells, $($changes.Count) changes, $($projectiles.Count) projectiles"
}
$result=[ordered]@{format='EX24/1';assemblies=$hashes;scope='Unmodified SimulateExplosion/TryAddPoint/CalculateImpulseAndDamage/PostprocessExplosions, actual ChangeCell/DestroyCell, projectile spawning, SetCellOnFire and queued audio. Empty bodies/pickables and block callbacks; projectile/fire evolution absent. Exact particle strengths retained when the 2000-particle replacement pool is not exhausted. Explicit seeded RNGs.';cases=$exStates}
$json=ConvertTo-Json -InputObject $result -Depth 35 -Compress
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),$json)
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'reference.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$bytes=[Text.Encoding]::UTF8.GetBytes($json);$zip.Write($bytes,0,$bytes.Length)}finally{$zip.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='EX24/1';cases=$exStates.Count;assemblies=$hashes;metadata_sha256=(Get-FileHash (Join-Path $root 'src/data/explosion-properties24.json')).Hash.ToLowerInvariant();sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
