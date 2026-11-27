# Dot-source after the CPU assembly/BlocksData setup. No game methods are patched.
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
function Initialize-ReferenceExplosions {
 $script:exTerrain=New-ObjectOf 'Game.Terrain';$script:exSub=New-ObjectOf 'Game.SubsystemTerrain';Set-Property $exSub 'Terrain' $exTerrain
 $updater=New-Blank 'Game.TerrainUpdater';Set-Field $updater 'm_terrain' $exTerrain;Set-Property $exSub 'TerrainUpdater' $updater
 $script:exBehaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
 for($i=0;$i-lt1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)}
 Set-Field $exBehaviors 'm_blockBehaviorsByContents' $all;Set-Field $exSub 'm_subsystemBlockBehaviors' $exBehaviors
 $script:ex=New-ObjectOf 'Game.SubsystemExplosions';$bodies=New-ObjectOf 'Game.SubsystemBodies';Set-Field $ex 'm_subsystemTerrain' $exSub;Set-Field $ex 'm_subsystemBodies' $bodies
 $info=New-Blank 'Game.SubsystemGameInfo';$script:exProjectiles=New-ObjectOf 'Game.SubsystemProjectiles';Set-Field $exProjectiles 'm_subsystemTerrain' $exSub;Set-Field $exProjectiles 'm_subsystemGameInfo' $info
 Set-Field $ex 'm_subsystemProjectiles' $exProjectiles
 $script:exAudio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $exAudio 'm_subsystemTime' (New-Blank 'Game.SubsystemTime')
 (Read-Field $exAudio 'm_listenerPositions').Add((Vec3 17 73 -11))
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' $bodies
 $script:exFire=New-ObjectOf 'Game.SubsystemFireBlockBehavior';Set-Property $exFire 'SubsystemTerrain' $exSub
 $picks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $picks 'm_subsystemGameInfo' $info
 Set-Field $ex 'm_subsystemPickables' $picks;Set-Field $ex 'm_subsystemBlockBehaviors' $exBehaviors
 Set-Field $ex 'm_subsystemAudio' $exAudio;Set-Field $ex 'm_subsystemNoise' $noise;Set-Field $ex 'm_subsystemFireBlockBehavior' $exFire
 $script:exRandom=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $ex 'm_random' $exRandom
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
 $cache.Invoke($null,@('Textures/FireParticle',$texture))|Out-Null
 $script:exParticles=New-ObjectOf 'Game.ExplosionParticleSystem';Set-Field $ex 'm_explosionParticleSystem' $exParticles
}
function New-Pressure($type,$x,$y,$z,$outside){
 $t=$game.GetType('Game.SubsystemExplosions').GetNestedType('SparseSpatialArray`1',[Reflection.BindingFlags]::NonPublic).MakeGenericType($type)
 return [Activator]::CreateInstance($t,@([int]$x,[int]$y,[int]$z,$outside))
}
function Get-ExplosionProjectiles {
 $out=@();foreach($p in $exProjectiles.Projectiles){$out+=,[ordered]@{value=$p.Value;position=@($p.Position.X,$p.Position.Y,$p.Position.Z);velocity=@($p.Velocity.X,$p.Velocity.Y,$p.Velocity.Z);angular=@($p.AngularVelocity.X,$p.AngularVelocity.Y,$p.AngularVelocity.Z);stop=[int]$p.ProjectileStoppedAction;incendiary=$p.IsIncendiary;trail=$(if($p.TrailParticleSystem){[ordered]@{size=(Read-Field $p.TrailParticleSystem 'm_size');duration=(Read-Field $p.TrailParticleSystem 'm_maxDuration')}}else{$null})}};return ,$out
}
function Get-ExplosionRequests {
 $out=@();foreach($r in (Read-Field $ex 'm_queuedExplosions')){$out+=,[ordered]@{cell=@($r.X,$r.Y,$r.Z);pressure=$r.Pressure;incendiary=$r.IsIncendiary;silent=$r.NoExplosionSound}};return ,$out
}
