# CPU oracle: real SubsystemProjectiles.AddProjectile/Update, collision queries and DamageItem.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/projectiles24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -Shapes -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
$game.GetType('Game.ContentManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$audioChoices=[ordered]@{}
foreach($pair in @(@('splash','Audio/Splashes'),@('sizzle','Audio/Sizzles'))){$list=$engine.GetType('Engine.Content.ContentCache').GetMethod('List').Invoke($null,@($pair[1]));$audioChoices[$pair[0]]=@($list|ForEach-Object{$_.Name})}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location) -TypeDefinition @'
public sealed class StableProjectile : Game.Projectile {
 public int Identity;
 public override int GetHashCode() { return Identity; }
 public static Game.Projectile Copy(Game.Projectile p,int id) {
  return new StableProjectile {Identity=id,Value=p.Value,Position=p.Position,Velocity=p.Velocity,CreationTime=p.CreationTime,Light=p.Light,ToRemove=p.ToRemove,Rotation=p.Rotation,AngularVelocity=p.AngularVelocity,IsInWater=p.IsInWater,LastNoiseTime=p.LastNoiseTime,Owner=p.Owner,ProjectileStoppedAction=p.ProjectileStoppedAction,TrailParticleSystem=p.TrailParticleSystem,TrailOffset=p.TrailOffset,NoChunk=p.NoChunk,IsIncendiary=p.IsIncendiary};
 }
}
'@
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Matrix-Array($m){@($m.M11,$m.M12,$m.M13,$m.M14,$m.M21,$m.M22,$m.M23,$m.M24,$m.M31,$m.M32,$m.M33,$m.M34,$m.M41,$m.M42,$m.M43,$m.M44)}
function Snapshot-Projectile($p){[ordered]@{id=$p.GetHashCode();value=$p.Value;position=(V $p.Position);velocity=(V $p.Velocity);rotation=(V $p.Rotation);angular=(V $p.AngularVelocity);water=$p.IsInWater;last_noise=$p.LastNoiseTime;creation_time=$p.CreationTime;removed=$p.ToRemove;no_chunk=$p.NoChunk;incendiary=$p.IsIncendiary;stop=[int]$p.ProjectileStoppedAction;trail=$(if($p.TrailParticleSystem){[ordered]@{size=(Read-Field $p.TrailParticleSystem 'm_size');duration=(Read-Field $p.TrailParticleSystem 'm_maxDuration');position=(V $p.TrailParticleSystem.Position);stopped=$p.TrailParticleSystem.IsStopped;offset=(V $p.TrailOffset)}}else{$null})}}
foreach($name in @('WaterSplashParticle','MagmaSplashParticle')){
 $texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Textures/$name",$texture))|Out-Null
}
$props=@();foreach($i in 0..1023){$b=$blocks[$i];$powers=@();foreach($d in 0..15){$powers+=,$b.GetProjectilePower($i-bor($d-shl14))};$props+=,[ordered]@{id=$i;damping=$b.ProjectileDamping;tip=$b.ProjectileTipOffset;disintegrates=$b.DisintegratesOnHit;stickable=$b.IsStickable;align=$b.AlignToVelocity;resilience=$b.ProjectileResilience;stick_probability=$b.ProjectileStickProbability;power=$powers}}
$metadata=[ordered]@{format='PJ24/1';assemblies=$hashes;items=$props}
[IO.File]::WriteAllText((Join-Path $root 'src/data/projectile-properties24.json'),(ConvertTo-Json -InputObject $metadata -Depth 12 -Compress))
$cases=@(
 @{name='air';ticks=60;value=79;position=@(.5,80,.5);velocity=@(8,3,-4);no_floor=$true},
 @{name='all_contents_air';ticks=8;all=$true;position=@(.5,80,.5);velocity=@(8,3,-4);no_floor=$true},
 @{name='floor';ticks=180;position=@(.5,70,.5);velocity=@(2,-3,1)},
 @{name='wall_x';ticks=120;position=@(.5,66,.5);velocity=@(25,2,0);boxes=,@(2,65,-6,2,72,6,1)},
 @{name='wall_z';ticks=120;position=@(.5,66,.5);velocity=@(0,2,-25);boxes=,@(-6,65,-2,6,72,-2,1)},
 @{name='ceiling';ticks=120;position=@(.5,66,.5);velocity=@(1,20,2);boxes=,@(-6,68,-6,6,68,6,1)},
 @{name='slab';ticks=120;position=@(.25,68,.25);velocity=@(0,-4,0);boxes=,@(0,65,0,0,65,0,52)},
 @{name='stairs';ticks=120;position=@(.25,68,.75);velocity=@(0,-4,0);boxes=,@(0,65,0,0,65,0,49)},
 @{name='stop_disappear';ticks=140;position=@(.5,65.25,.5);velocity=@(.5,-2,0);stop=1},
 @{name='multiple_deferred_removals';ticks=30;values=@(79,79);position=@(.5,65.25,.5);velocity=@(.5,-2,0);stop=1;trail=$true},
 @{name='stop_do_nothing';ticks=140;position=@(.5,65.25,.5);velocity=@(.5,-2,0);stop=2},
 @{name='arrow_sticks';ticks=15;value=192;position=@(.5,66,.5);velocity=@(30,0,0);boxes=,@(2,65,-6,2,72,6,2)},
 @{name='bullet_bounce';ticks=15;value=214;position=@(.5,66,.5);velocity=@(30,0,0);boxes=,@(2,65,-6,2,72,6,1)},
 @{name='disintegrates_on_hit';ticks=8;value=85;position=@(.5,66,.5);velocity=@(30,0,0);boxes=,@(2,65,-6,2,72,6,1)},
 @{name='tool_wears_on_stop';ticks=140;value=36;position=@(.5,65.25,.5);velocity=@(.5,-2,0)},
 @{name='tool_breaks_on_stop';ticks=140;value=(36-bor(240-shl18));position=@(.5,65.25,.5);velocity=@(.5,-2,0)},
 @{name='break_glass';ticks=90;position=@(.5,66,.5);velocity=@(30,0,0);boxes=,@(2,65,-6,2,72,6,15)},
 @{name='embedded';ticks=8;position=@(.5,65.5,.5);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,3)},
 @{name='unloaded';ticks=10;position=@(.5,67,.5);velocity=@(2,3,0);unloaded=$true;trail=$true},
 @{name='invalid_chunk';ticks=10;position=@(.5,67,.5);velocity=@(2,3,0);invalid=$true;trail=$true},
 @{name='unloaded_expiry';ticks=5;position=@(.5,67,.5);velocity=@(2,3,0);unloaded=$true;start_time=39.95},
 @{name='expiry';ticks=5;position=@(.5,80,.5);velocity=@(2,3,0);no_floor=$true;start_time=39.95},
 @{name='water_enter';ticks=90;position=@(.5,72,.5);velocity=@(1,-4,2);boxes=,@(-8,65,-8,8,68,8,18);trail=$true},
 @{name='water_skip';ticks=30;position=@(.5,69.1,.5);velocity=@(30,-1,0);boxes=,@(-8,65,-8,16,68,8,18)},
 @{name='water_cancelled_xz';ticks=30;position=@(.5,69.1,.5);velocity=@(30,-1,-30);boxes=,@(-8,65,-16,16,68,8,18)},
 @{name='water_spawn';ticks=60;position=@(.5,67,.5);velocity=@(2,3,0);boxes=,@(-8,65,-8,8,68,8,18);trail=$true},
 @{name='magma_enter';ticks=50;value=105;position=@(.5,72,.5);velocity=@(0,-4,0);boxes=,@(-8,65,-8,8,68,8,92)},
 @{name='fire_timer';ticks=40;value=105;position=@(.5,65.3,.5);velocity=@(0,0,0);boxes=,@(0,65,1,0,65,1,(104-bor(4-shl14)));stop=2},
 @{name='incendiary_wood';ticks=40;position=@(.5,66,.5);velocity=@(30,0,0);incendiary=$true;boxes=,@(2,65,-6,2,72,6,9)},
 @{name='body_bounce';ticks=30;position=@(.5,66,.5);velocity=@(8,0,0);body=@(2.2,65,.5)},
 @{name='body_burning';ticks=30;position=@(.5,66,.5);velocity=@(8,0,0);body=@(2.2,65,.5);body_fire=0;incendiary=$true},
 @{name='body_without_fire_component';ticks=30;position=@(.5,66,.5);velocity=@(8,0,0);body=@(2.2,65,.5);incendiary=$true},
 @{name='body_before_wall';ticks=30;position=@(1.7,66,.5);velocity=@(9,0,0);body=@(2.2,65,.5);body_fire=12;incendiary=$true;boxes=,@(2,65,-6,2,72,6,1)},
 @{name='wall_before_body';ticks=30;position=@(.9,66,.5);velocity=@(9,0,0);body=@(1.7,65,.5);body_fire=0;incendiary=$true;boxes=,@(1,65,-6,1,72,6,1)},
 @{name='trail_rotating_offset';ticks=40;position=@(.5,80,.5);velocity=@(1,2,3);no_floor=$true;trail=$true;offset=@(.2,.3,.4)}
)
$cases+=@{name='reload_in_air';ticks=40;position=@(.5,80,.5);velocity=@(2,3,1);no_floor=$true;trail=$true;incendiary=$true;reload_at=10;stop=2}
$cases+=@{name='reload_in_water';ticks=35;position=@(.5,67,.5);velocity=@(2,3,1);boxes=,@(-8,65,-8,8,68,8,18);trail=$true;reload_at=10}
$cases+=@{name='reload_unloaded';ticks=12;position=@(.5,67,.5);velocity=@(2,3,1);unloaded=$true;trail=$true;reload_at=5}
$cases+=@{name='reload_removed';ticks=4;position=@(.5,80,.5);velocity=@(2,3,1);no_floor=$true;start_time=39.99;reload_at=2}
$rows=@();$dt=[single](1.0/30)
foreach($case in $cases){
 Initialize-ReferenceExplosions
 $ps=$exProjectiles;$sub=$exSub;$terrain=$exTerrain;$info=Read-Field $ps 'm_subsystemGameInfo';$time=Read-Field $exAudio 'm_subsystemTime'
 $removedLog=[Collections.Generic.List[int]]::new();$removeHandler={param($p)$removedLog.Add($p.GetHashCode())}.GetNewClosure();$ps.add_ProjectileRemoved($removeHandler)
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]31415)))
 Set-Field $time 'm_gameTimeDelta' $dt
 $particles=New-ObjectOf 'Game.SubsystemParticles';$soundMaterials=New-ObjectOf 'Game.SubsystemSoundMaterials';Set-Field $soundMaterials 'm_subsystemTerrain' $sub
 $fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub;Set-Property $fluid 'SubsystemTime' $time
 $picks=Read-Field $ex 'm_subsystemPickables';$rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42))
 foreach($pair in @(@('m_random',$rng),@('m_subsystemBodies',(Read-Field $ex 'm_subsystemBodies')),@('m_subsystemTime',$time),@('m_subsystemAudio',$exAudio),@('m_subsystemNoise',(Read-Field $ex 'm_subsystemNoise')),@('m_subsystemPickables',$picks),@('m_subsystemParticles',$particles),@('m_subsystemBlockBehaviors',$exBehaviors),@('m_subsystemFireBlockBehavior',$exFire),@('m_subsystemExplosions',$ex),@('m_subsystemSoundMaterials',$soundMaterials),@('m_subsystemFluidBlockBehavior',$fluid))){Set-Field $ps $pair[0] $pair[1]}
 Set-Field $sub 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 $blocksTexture=New-ObjectOf 'Game.SubsystemBlocksTexture';Set-Property $blocksTexture 'BlocksTexture' ([Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D')));$subs.Add($blocksTexture);Set-Field $project 'm_subsystems' $subs;Set-Field $sub 'm_project' $project
 foreach($dependency in @($exAudio,$soundMaterials,$particles,$picks,(Read-Field $ex 'm_subsystemBodies'),$sub,(New-Blank 'Game.SubsystemSky'),$time,(Read-Field $ex 'm_subsystemNoise'),$ex,$info,$exBehaviors,$fluid,$exFire)){$subs.Add($dependency)}
 if(!$case.unloaded){for($cx=-2;$cx-le2;$cx++){for($cz=-2;$cz-le2;$cz++){$chunk=$terrain.AllocateChunk($cx,$cz);$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),$(if($case.invalid){'InvalidContents4'}else{'Valid'}))}}}
 $boxes=@();if(!$case.no_floor){$boxes+=,@(-16,64,-16,16,64,16,3)};if($case.boxes){$boxes+=@($case.boxes)}
 foreach($b in $boxes){for($x=$b[0];$x-le$b[3];$x++){for($y=$b[1];$y-le$b[4];$y++){for($z=$b[2];$z-le$b[5];$z++){if($terrain.GetChunkAtCell($x,$z)){$terrain.SetCellValueFast($x,$y,$z,$b[6])}}}}}
 $body=$null;$bodyFire=$null;$bodyDescriptor=$null
 if($case.body){
  $body=New-ObjectOf 'Game.ComponentBody';$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$cf=$entity.GetType().GetField('m_components',$flags);$cf.SetValue($entity,[Activator]::CreateInstance($cf.FieldType));Set-Field $body 'm_entity' $entity
  $p=$case.body;$body.Position=Vec3 $p[0] $p[1] $p[2];Set-Property $body 'BoxSize' (Vec3 .5 1.77 .5)
  if($case.ContainsKey('body_fire')){$bodyFire=New-ObjectOf 'Game.ComponentOnFire';Set-Field $bodyFire 'm_fireDuration' ([single]$case.body_fire);(Read-Field $entity 'm_components').Add($bodyFire)}
  $bodies=Read-Field $ex 'm_subsystemBodies';$bodies.GetType().GetMethod('AddBody',$flags).Invoke($bodies,@($body))|Out-Null
  $bodyDescriptor=[ordered]@{position=(V $body.Position);bounds_min=(V $body.BoundingBox.Min);bounds_max=(V $body.BoundingBox.Max);fire=$(if($bodyFire){Read-Field $bodyFire 'm_fireDuration'}else{$null})}
 }
 $values=if($case.all){@(0..1023)}elseif($case.ContainsKey('values')){$case['values']}else{@($(if($case.value){[int]$case.value}else{79}))}
 $initial=@();$identity=17
 foreach($value in $values){
  $p=$case.position;$v=$case.velocity;$item=$ps.AddProjectile($value,(Vec3 $p[0] $p[1] $p[2]),(Vec3 $v[0] $v[1] $v[2]),(Vec3 1 2 3),$null)
  $item.IsIncendiary=[bool]$case.incendiary;if($case.ContainsKey('stop')){$item.ProjectileStoppedAction=[Enum]::ToObject($game.GetType('Game.ProjectileStoppedAction'),[int]$case.stop)}
  if($case.trail){$trail=[Activator]::CreateInstance($game.GetType('Game.SmokeTrailParticleSystem'),@([int]15,[single]1,[single]2,$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)));$offset=if($case.offset){Vec3 $case.offset[0] $case.offset[1] $case.offset[2]}else{Vec3 0 0 0};$ps.AddTrail($item,$offset,$trail)}
  $stable=[StableProjectile]::Copy($item,$identity);$list=Read-Field $ps 'm_projectiles';$list[$list.Count-1]=$stable;$identity++
  $initial+=,(Snapshot-Projectile $stable)
 }
 $elapsed=[double]$case.start_time;$frames=@()
 for($tick=1;$tick-le$case.ticks;$tick++){
  $reload=$null
  if($case.reload_at-eq$tick){
   $before=@($ps.Projectiles|ForEach-Object{Snapshot-Projectile $_});$ids=@($ps.Projectiles|ForEach-Object{$_.GetHashCode()})
   $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'))
   $ps.GetType().GetMethod('Save',$flags).Invoke($ps,(,$values))|Out-Null
   $saved=@();$n=0;foreach($v in $values['Projectiles'].Values){$saved+=,[ordered]@{id=$ids[$n];value=$v['Value'];position=(V $v['Position']);velocity=(V $v['Velocity']);creation_time=$v['CreationTime']};$n++}
   $ps=New-ObjectOf 'Game.SubsystemProjectiles';Set-Field $ps 'm_project' $project
   $ps.GetType().GetMethod('Load',$flags).Invoke($ps,(,$values))|Out-Null
   $rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $ps 'm_random' $rng;$ps.add_ProjectileRemoved($removeHandler)
   $n=0;$list=Read-Field $ps 'm_projectiles';foreach($item in @($ps.Projectiles)){$list[$n]=[StableProjectile]::Copy($item,$ids[$n]);$n++}
   $reload=[ordered]@{before=$before;saved=$saved;after=@($ps.Projectiles|ForEach-Object{Snapshot-Projectile $_})}
  }
  $elapsed+=[double]$dt;Set-Property $info 'TotalElapsedGameTime' $elapsed;Set-Field $time 'm_gameTime' $elapsed
  try{$ps.Update($dt)}catch{throw "$($case.name) tick $tick $($_.Exception.GetBaseException())"}
  $items=@($ps.Projectiles|ForEach-Object{Snapshot-Projectile $_});$pickables=@($picks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=(V $_.Position);velocity=(V $_.Velocity);creation_time=$_.CreationTime;stuck=$(if($_.StuckMatrix){Matrix-Array $_.StuckMatrix}else{$null})}})
  $changes=@();foreach($q in (Read-Field $sub 'm_modifiedCells').Keys){$changes+=,@($q.X,$q.Y,$q.Z,$terrain.GetCellValue($q.X,$q.Y,$q.Z))}
  $particleTypes=@();foreach($pt in (Read-Field $particles 'm_particleSystems').Keys){$particleTypes+=,$pt.GetType().Name}
  $audio=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;pitch=$_.Pitch;time=$_.Time;volume=$_.Volume;pan=$_.Pan}})
  $frames+=,[ordered]@{time=$elapsed;items=$items;pickables=$pickables;changes=$changes;queued=(Get-ExplosionRequests);random=$rng.State;particle_types=$particleTypes;body_fire=$(if($bodyFire){Read-Field $bodyFire 'm_fireDuration'}else{$null});audio=$audio;audio_random=(Read-Field $exAudio 'm_random').State;removed_ids=@($removedLog.ToArray());reload=$reload}
 }
 $rows+=,[ordered]@{name=$case.name;unloaded=[bool]$case.unloaded;invalid=[bool]$case.invalid;boxes=$boxes;initial=$initial;frames=$frames;body=$bodyDescriptor}
 Write-Host "Exported original projectile $($case.name): $($frames.Count) frames"
}
$data=[ordered]@{format='PJ24/1';assemblies=$hashes;scope='Unmodified AddProjectile/Update/Save/Load and actual terrain/body raycasts/DamageItem/OnFire. Subsystem-only reloads use an explicit fresh seed, without reloading other subsystems. Actual embedded package index and PlayRandomSound select and queue splash/sizzle audio. Stable hash subclasses only change object identity for periodic scheduling. Bodies have no high-speed attack encounters; block callbacks empty; no particle/pickable ticks or graphics/audio-device updates. Impact material names omitted by common CPU setup.';dt=$dt;audio_choices=$audioChoices;cases=$rows}
$json=ConvertTo-Json -InputObject $data -Depth 35 -Compress;$bytes=[Text.Encoding]::UTF8.GetBytes($json)
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),$json)
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'reference.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$zip.Write($bytes,0,$bytes.Length)}finally{$zip.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='PJ24/1';assemblies=$hashes;cases=$rows.Count;frames=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;metadata_sha256=(Get-FileHash (Join-Path $root 'src/data/projectile-properties24.json')).Hash.ToLowerInvariant();sha256=(Get-FileHash (Join-Path $OutputDirectory 'reference.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
