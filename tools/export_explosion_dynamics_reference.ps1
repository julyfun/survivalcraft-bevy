# Execute the original postprocess against real Entity/Body/Health/Damage/OnFire components.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/explosion24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Bodies-State($list){
 $out=@();foreach($body in $list){
  $e=$body.Entity
  $health=$e.FindComponent($game.GetType('Game.ComponentHealth'),$null,$false)
  $damage=$e.FindComponent($game.GetType('Game.ComponentDamage'),$null,$false)
  $fire=$e.FindComponent($game.GetType('Game.ComponentOnFire'),$null,$false)
  $out+=,[ordered]@{position=(V $body.Position);bounds_min=(V $body.BoundingBox.Min);bounds_max=(V $body.BoundingBox.Max);mass=$body.Mass;impulse=(V (Read-Field $body 'm_totalImpulse'));shaking=(Read-Field $body 'm_shakingStrength');health=$(if($health){$health.Health}else{$null});invulnerable=$(if($health){$health.IsInvulnerable}else{$false});hitpoints=$(if($damage){$damage.Hitpoints}else{$null});fire=$(if($fire){Read-Field $fire 'm_fireDuration'}else{$null})}
 };return ,$out
}
function Picks-State {
 $out=@();foreach($p in $exPicks.Pickables){$out+=,[ordered]@{value=$p.Value;count=$p.Count;position=(V $p.Position);velocity=(V $p.Velocity);to_remove=$p.ToRemove}};return ,$out
}
function Projectiles-State {
 $out=@();foreach($p in $exProjectiles.Projectiles){$out+=,[ordered]@{value=$p.Value;position=(V $p.Position);velocity=(V $p.Velocity);angular=(V $p.AngularVelocity);stop=[int]$p.ProjectileStoppedAction;incendiary=$p.IsIncendiary;trail=$(if($p.TrailParticleSystem){[ordered]@{size=(Read-Field $p.TrailParticleSystem 'm_size');duration=(Read-Field $p.TrailParticleSystem 'm_maxDuration')}}else{$null})}};return ,$out
}
$cases=@();foreach($pressure in @(0,1,60,360,2160,100000)){
 foreach($seed in @(1,42,9217)){$cases+=@{name="air_${pressure}_seed_$seed";pressure=$pressure;seed=$seed;wall=$false;sound=$true}}
}
$cases+=@{name='bedrock_shield';pressure=2160;seed=42;wall=$true;sound=$true}
$cases+=@{name='wood_debris_with_existing_projectiles';pressure=360;seed=42;wall=$true;wall_value=9;sound=$true}
$cases+=@{name='silent';pressure=360;seed=42;wall=$false;sound=$false}
$states=@()
foreach($case in $cases){
 Initialize-ReferenceExplosions
 foreach($b in $blocks|Select-Object -Unique){Set-Field $b 'Random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int](9217-bxor$b.BlockIndex))))}
 $exRandom.Seed([int]$case.seed)
 $script:exPicks=Read-Field $ex 'm_subsystemPickables';$bodies=Read-Field $ex 'm_subsystemBodies'
 for($cx=-2;$cx-le2;$cx++){for($cz=-2;$cz-le2;$cz++){$null=$exTerrain.AllocateChunk($cx,$cz)}}
 $wallValue=if($case.wall_value){[int]$case.wall_value}else{1}
 if($case.wall){for($y=55;$y-le80;$y++){for($z=-12;$z-le12;$z++){$exTerrain.SetCellValueFast(2,$y,$z,$wallValue)}}}
 $bodyList=@()
 for($i=0;$i-lt12;$i++){
  $body=New-ObjectOf 'Game.ComponentBody'
  $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'))
  $cf=$entity.GetType().GetField('m_components',$flags);$cf.SetValue($entity,[Activator]::CreateInstance($cf.FieldType))
  Set-Field $body 'm_entity' $entity;(Read-Field $entity 'm_components').Add($body)
  Set-Property $body 'BoxSize' (Vec3 .5 1.77 .5);Set-Property $body 'Mass' ([single](@(0,1,20,60,70,350,400)[$i%7]))
  $body.Position=Vec3 (($i%6)*2+.5) 65 ([Math]::Floor($i/6)*-3+.5)
  Set-Field $body 'm_crouchFactor' ([single]$(if($i%3-eq0){1}else{0}))
  Set-Field $body 'm_totalImpulse' (Vec3 .25 -.5 1)
  if($i-ne2){
   $health=New-ObjectOf 'Game.ComponentHealth';$creature=New-Blank 'Game.ComponentCreature'
   Set-Field $health 'm_componentCreature' $creature;Set-Property $health 'Health' ([single]$(if($i-eq4){0}else{1}));Set-Property $health 'IsInvulnerable' ([bool]($i-eq3));Set-Field $health 'm_entity' $entity
   (Read-Field $entity 'm_components').Add($health)
  }
  if($i%2-eq0){$damage=New-ObjectOf 'Game.ComponentDamage';Set-Property $damage 'Hitpoints' ([single]$(if($i-eq4){0}else{1}));Set-Field $damage 'm_entity' $entity;(Read-Field $entity 'm_components').Add($damage)}
  if($i%3-ne1){$fire=New-ObjectOf 'Game.ComponentOnFire';Set-Field $fire 'm_fireDuration' ([single]$(if($i-eq6){12}else{0}));Set-Field $fire 'm_entity' $entity;(Read-Field $entity 'm_components').Add($fire)}
  $bodies.GetType().GetMethod('AddBody',$flags).Invoke($bodies,@($body))|Out-Null;$bodyList+=,$body
 }
 foreach($x in @(-.5,.5,1.5,3.5,7.5,12.5,18.5)){
  foreach($value in @(1,9,15,105,106,18,214)){
   $p=$exPicks.AddPickable($value,3,(Vec3 $x 65 .5),(Vec3 1 2 -3),$null)
   if($value-eq214){$p.ToRemove=$true} # The original postprocess still visits removed items.
  }
 }
 foreach($x in @(.5,3.5,12.5,18.5)){$null=$exProjectiles.AddProjectile(79,(Vec3 $x 65 -.5),(Vec3 -1 2 3),(Vec3 1 2 3),$null)}
 $before=[ordered]@{bodies=(Bodies-State $bodyList);pickables=(Picks-State);projectiles=(Projectiles-State)}
 $center=@(0,65,0)
 Set-Field $ex 'm_pressureByPoint' (New-Pressure ([single]) 0 65 0 ([single]0))
 $st=$game.GetType('Game.SubsystemExplosions').GetNestedType('SurroundingPressurePoint',[Reflection.BindingFlags]::NonPublic)
 Set-Field $ex 'm_surroundingPressureByPoint' (New-Pressure $st 0 65 0 ([Activator]::CreateInstance($st)))
 $ex.GetType().GetMethod('SimulateExplosion',$flags).Invoke($ex,@([int]0,[int]65,[int]0,[single]$case.pressure,$false))|Out-Null
 $generated=@($exProjectiles.Projectiles.Count-$before.projectiles.Count)
 try{$ex.GetType().GetMethod('PostprocessExplosions',$flags).Invoke($ex,@([bool]$case.sound))|Out-Null}catch{throw "$($case.name) $($_.Exception.GetBaseException())"}
 $after=[ordered]@{bodies=(Bodies-State $bodyList);pickables=(Picks-State);projectiles=(Projectiles-State)}
 $queued=@((Read-Field $ex 'm_queuedExplosions')|ForEach-Object{[ordered]@{cell=@($_.X,$_.Y,$_.Z);pressure=$_.Pressure;incendiary=$_.IsIncendiary;silent=$_.NoExplosionSound}})
 $sound=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;pitch=$_.Pitch;time=$_.Time;volume=$_.Volume}})
 $states+=,[ordered]@{name=$case.name;pressure=$case.pressure;seed=$case.seed;wall=$case.wall;wall_value=$wallValue;sound=$case.sound;before=$before;after=$after;queued=$queued;random=$exRandom.State;audio=$sound;generated=$generated[0]}
 Write-Host "Exported explosion dynamics $($case.name)"
}
$result=[ordered]@{format='ED24/1';assemblies=$hashes;scope='Unmodified SimulateExplosion/PostprocessExplosions with actual body, health, damage, on-fire, pickable and projectile instances. No ticks after explosion. Empty block behavior callbacks.';cases=$states}
$json=ConvertTo-Json -InputObject $result -Depth 35 -Compress
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'dynamics.json'),$json)
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'dynamics.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$bytes=[Text.Encoding]::UTF8.GetBytes($json);$zip.Write($bytes,0,$bytes.Length)}finally{$zip.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='ED24/1';assemblies=$hashes;cases=$states.Count;sha256=(Get-FileHash (Join-Path $OutputDirectory 'dynamics.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'dynamics-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
