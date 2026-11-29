[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/weapon-aim-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_combat.ps1')
function Aim-Setup($case){
 Setup-Combat @{tool=$case.value;creative=[bool]$case.creative;strength=$case.strength}
 $script:aimBody=$combatBody;$aimBody.Rotation=$engine.GetType('Engine.Quaternion').GetField('Identity',$sf).GetValue($null)
 $aimBody.Velocity=Vec3 $case.velocity[0] $case.velocity[1] $case.velocity[2]
 Set-Property $aimBody 'CanCrouch' $true
 Set-Property $aimBody 'CrouchFactor' ([single]$case.crouch);Set-Property $aimBody 'ImmersionFactor' ([single]$case.immersion)
 if($aimBody.CrouchFactor-ne[single]$case.crouch-or$aimBody.ImmersionFactor-ne[single]$case.immersion){throw 'Original body rejected requested context'}
 $script:aimModel=New-ObjectOf 'Game.ComponentHumanModel';Set-Field $aimModel 'm_componentCreature' $combatAttacker
 Set-Field $aimModel 'm_eyePosition' (Vec3 .5 66.62 2.5);Set-Property $combatAttacker 'ComponentCreatureModel' $aimModel
 Set-Property $combatAttacker 'ComponentCreatureSounds' $footSounds
 $script:aimFirst=New-ObjectOf 'Game.ComponentFirstPersonModel';Set-Field $aimFirst 'm_entity' $combatAttackerEntity;(Read-Field $combatAttackerEntity 'm_components').Add($aimFirst)
 $script:aimSights=New-ObjectOf 'Game.ComponentAimingSights';Set-Property $combatAttacker 'ComponentAimingSights' $aimSights
 Set-Property $combatInventory 'ActiveSlotIndex' ([int]0)
 if($case.creative){
  $bag=New-ObjectOf 'Game.ComponentCreativeInventory';Set-Field $bag 'm_entity' $combatAttackerEntity
  $slots=Read-Field $bag 'm_slots';foreach($i in 0..25){$slots.Add(0)};Set-Property $bag 'OpenSlotsCount' ([int]26);$bag.AddSlotItems(0,[int]$case.value,1);Set-Property $bag 'ActiveSlotIndex' ([int]0)
  Set-Property $combatMiner 'Inventory' $bag;$script:combatInventory=$bag
 }
 # Actual first-person orders and ShowAimingSights are recorded; Draw/viewport is not run.
 $script:aimProjectile=New-ObjectOf 'Game.SubsystemProjectiles';Set-Field $aimProjectile 'm_subsystemTerrain' $exSub;Set-Field $aimProjectile 'm_subsystemGameInfo' $navInfo
 Set-Field $aimProjectile 'm_subsystemBlockBehaviors' $exBehaviors
 $script:aimBehavior=New-ObjectOf ('Game.Subsystem'+$case.weapon+'BlockBehavior')
 $seed=if($case.ContainsKey('seed')){[int]$case.seed}else{42}
 $script:aimRandom=[Activator]::CreateInstance($game.GetType('Game.Random'),@($seed))
 foreach($p in @(@('m_subsystemTime',$clock),@('m_subsystemProjectiles',$aimProjectile),@('m_subsystemAudio',$exAudio),@('m_random',$aimRandom))){Set-Field $aimBehavior $p[0] $p[1]}
 if($case.weapon-eq'Musket'){
  Set-Field $aimBehavior 'm_subsystemTerrain' $exSub;Set-Field $aimBehavior 'm_subsystemParticles' $combatParticles
  Set-Field $aimBehavior 'm_subsystemNoise' (@((Read-Field $combatProject 'm_subsystems')|Where-Object{$_.GetType().FullName-eq'Game.SubsystemNoise'})[0])
  $texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'));$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/GunSmokeParticle',$texture))|Out-Null
 }
 $arrow=New-ObjectOf 'Game.SubsystemArrowBlockBehavior';Set-Field $arrow 'm_subsystemProjectiles' $aimProjectile
 $all=Read-Field $exBehaviors 'm_blockBehaviorsByContents';$a=[Array]::CreateInstance($game.GetType('Game.SubsystemBlockBehavior'),1);$a[0]=$arrow;$all[192]=$a
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/SmokeParticle',([Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D')))))|Out-Null
 if($case.wall){foreach($x in -1..2){foreach($y in 65..68){$exTerrain.SetCellValueFast($x,$y,1,3)}}}
 (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add((Vec3 .5 66.62 2.5))
}
function Aim-Snapshot([bool]$abort){
 $projectiles=@();foreach($p in $aimProjectile.Projectiles){$projectiles+=,[ordered]@{value=$p.Value;position=(V $p.Position);velocity=(V $p.Velocity);angular=(V $p.AngularVelocity);stop=[int]$p.ProjectileStoppedAction;incendiary=$p.IsIncendiary;owner=([object]::ReferenceEquals($p.Owner,$combatAttacker));trail=$(if($p.TrailParticleSystem){[ordered]@{size=(Read-Field $p.TrailParticleSystem 'm_size');duration=(Read-Field $p.TrailParticleSystem 'm_maxDuration')}}else{$null})}}
 return [ordered]@{abort=$abort;value=$combatInventory.GetSlotValue(0);count=$combatInventory.GetSlotCount(0);aim_start=$(if((Read-Field $aimBehavior 'm_aimStartTimes').ContainsKey($combatMiner)){(Read-Field $aimBehavior 'm_aimStartTimes')[$combatMiner]}else{$null});random=$aimRandom.State;projectiles=$projectiles;sounds=(Queued-Sounds);messages=@((Read-Field $combatMessages 'm_messages')|ForEach-Object{$_.LabelWidget.Text});hand=$aimModel.AimHandAngleOrder;offset=(V $aimModel.InHandItemOffsetOrder);rotation=(V $aimModel.InHandItemRotationOrder);first_offset=(V $aimFirst.ItemOffsetOrder);first_rotation=(V $aimFirst.ItemRotationOrder);sights_visible=$aimSights.IsSightsVisible;sights_direction=(V (Read-Field $aimSights 'm_sightsDirection'));impulse=(V (Read-Field $aimBody 'm_totalImpulse'));particles=@((Read-Field $combatParticles 'm_particleSystems').Keys|ForEach-Object{$_.GetType().Name});ranged_attacks=$combatAttacker.PlayerStats.RangedAttacks}
}
$cases=@()
foreach($creative in @($false,$true)){
 foreach($arrow in @(-1,0,1,2,3,4,8)){
  foreach($draw in @(0,3,4,14,15)){$cases+=@{name="bow-$creative-$arrow-$draw";weapon='Bow';value=(191-bor(((37-shl8)-bor(($arrow+1)-shl4)-bor$draw)-shl14));creative=$creative;states=@('Completed');times=@(123.25)}}
 }
 foreach($bolt in @(-1,5,6,7)){foreach($draw in @(0,7,15)){$cases+=@{name="crossbow-$creative-$bolt-$draw";weapon='Crossbow';value=(200-bor(((19-shl8)-bor(($bolt+1)-shl4)-bor$draw)-shl14));creative=$creative;states=@('Completed');times=@(123.25)}}}
 foreach($load in 0..3){foreach($bullet in @(-1,0,1,2)){foreach($hammer in @(0,4)){
  $cases+=@{name="musket-$creative-$load-$bullet-$hammer";weapon='Musket';value=(212-bor(((23-shl8)-bor(($bullet+1)-shl4)-bor$load-bor$hammer)-shl14));creative=$creative;states=@('Completed');times=@(123.25)}
 }}}
}
foreach($weapon in @('Bow','Crossbow','Musket')){
 $base=switch($weapon){'Bow'{191-bor((16-bor(37-shl8))-shl14)}'Crossbow'{200-bor((111-bor(19-shl8))-shl14)}'Musket'{212-bor((19-bor(23-shl8))-shl14)}}
 foreach($crouch in @(0,.0001,1)){
  $times=@(0.,.033333335,.1,.10000000149011612,.2,.4999999701976776,.5,.5000000001,.5000000596046448,1.5,2.1,2.5,7.1,8.5,8.999999,9.,9.999999,10.,10.00001)
  $cases+=@{name="$weapon-hold-$crouch";weapon=$weapon;value=$base;crouch=$crouch;states=@($times|ForEach-Object{'InProgress'})+@('Cancelled');times=$times+@(10.1)}
 }
 $cases+=@{name="$weapon-in-progress-completed";weapon=$weapon;value=$base;states=@('InProgress','InProgress','Completed');times=@(999.9,1000.6,1001.5);velocity=@(2,-1,3);strength=1.8}
 $wallValue=if($weapon-eq'Bow'){$base-bor(15-shl14)}elseif($weapon-eq'Musket'){$base-bor(4-shl14)}else{$base}
 $cases+=@{name="$weapon-wall";weapon=$weapon;value=$wallValue;states=@('Completed');times=@(21.6);wall=$true}
 $cases+=@{name="$weapon-immediate-cancel";weapon=$weapon;value=$base;states=@('Cancelled');times=@(123.25)}
 $times=@(1..61|ForEach-Object{[double]$_*[double][single](1./30.)})
 $cases+=@{name="$weapon-normal-hold-release";weapon=$weapon;value=$base;states=@($times|ForEach-Object{'InProgress'})+@('Completed');times=$times+@($times[-1]+[double][single](1./30.))}
 if($weapon-eq'Musket'){foreach($immersion in @(.4,.40000004,1)){$cases+=@{name="musket-wet-$immersion";weapon=$weapon;value=($base-bor(4-shl14));states=@('Completed');times=@(123.25);immersion=$immersion}}}
 foreach($creative in @($false,$true)){
  foreach($phase in @('InProgress','Cancelled','Completed')){
   $data=(255-shl8)-bor(1-shl16)-bor $(if($weapon-eq'Bow'){31}elseif($weapon-eq'Crossbow'){111}else{23})
   $value=(@{Bow=191;Crossbow=200;Musket=212}[$weapon])-bor(12-shl10)-bor($data-shl14)
   $cases+=@{name="$weapon-light-wear-unused-$creative-$phase";weapon=$weapon;value=$value;creative=$creative;states=@($phase);times=@(123.25)}
  }
 }
 foreach($seed in @(0,-9217)){
  $ready=$base-bor $(if($weapon-eq'Bow'){15-shl14}elseif($weapon-eq'Musket'){4-shl14}else{0})
  $cases+=@{name="$weapon-random-$seed";weapon=$weapon;value=$ready;seed=$seed;states=@('Completed');times=@(999.999);velocity=@(2,-1,3);strength=.7;crouch=1}
 }
}
$rows=@();$dt=[single](1./30.)
foreach($case in $cases){
 if(!$case.velocity){$case.velocity=@(0,0,0)};if(!$case.strength){$case.strength=1};$case.player=$true
 Aim-Setup $case;$initial=Aim-Snapshot $false;$frames=@()
 for($i=0;$i-lt$case.states.Count;$i++){
  Set-Field $clock 'm_gameTime' ([double]$case.times[$i]);Set-Field $clock 'm_gameTimeDelta' $dt;Set-Property $navInfo 'TotalElapsedGameTime' ([double]$case.times[$i]);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $aimSights.Update($dt);$aimFirst.ItemOffsetOrder=Vec3 0 0 0;$aimFirst.ItemRotationOrder=Vec3 0 0 0
  $ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 .5 66.62 2.5),(Vec3 0 0 -1)))
  $state=[Enum]::Parse($game.GetType('Game.AimState'),$case.states[$i]);$abort=$aimBehavior.OnAim($ray,$combatMiner,$state)
  $frames+=,[ordered]@{state=$case.states[$i];time=$case.times[$i];snapshot=(Aim-Snapshot $abort)}
 }
 $b=$aimBody.BoundingBox
 $context=[ordered]@{crouch=$aimBody.CrouchFactor;immersion=$aimBody.ImmersionFactor;strength=$combatAttacker.ComponentLevel.StrengthFactor;velocity=(V $aimBody.Velocity);eye=(V $aimModel.EyePosition);right=(V $aimBody.Matrix.Right);up=(V $aimBody.Matrix.Up)}
 $rows+=,[ordered]@{case=(Ordered-NavCase $case);context=$context;owner_bounds=@((V $b.Min),(V $b.Max));initial=$initial;frames=$frames};Write-Host "Executed original $($case.name)"
}
$launches=@()
foreach($wall in @($false,$true)){
 $launchCase=@{value=191;weapon='Bow';velocity=@(0,0,0);strength=1;wall=$wall}
 Aim-Setup $launchCase
 foreach($value in @(192,(192-bor(4-shl14)),214,85)){
  foreach($v in @(@(0,0,0),@(0,0,-28),@(10,1,-38),@(0,60,0),@(0,-60,0),@(80,0,0))){
   foreach($owner in @($false,$true)){
    $position=Vec3 .8 66.42 2.5;$velocity=Vec3 $v[0] $v[1] $v[2];$b=$aimBody.BoundingBox
    (Read-Field $aimProjectile 'm_projectiles').Clear()
    $p=$aimProjectile.FireProjectile($value,$position,$velocity,(Vec3 0 0 0),$(if($owner){$combatAttacker}else{$null}))
    $launches+=,[ordered]@{value=$value;position=(V $position);velocity=$v;tip=$blocks[$value-band1023].ProjectileTipOffset;bounds=$(if($owner){@((V $b.Min),(V $b.Max))}else{$null});wall=$wall;result=$(if($p){[ordered]@{position=(V $p.Position);velocity=(V $p.Velocity);incendiary=$p.IsIncendiary;stop=[int]$p.ProjectileStoppedAction}}else{$null})}
   }
  }
 }
 # The ray origin five metres ahead lies inside the owner's inflated bounds.
 foreach($z in @(-2.5,-2.1,7.5)){
  $position=Vec3 .5 66 $z;$velocity=Vec3 0 0 28;$b=$aimBody.BoundingBox
  $p=$aimProjectile.FireProjectile(192,$position,$velocity,(Vec3 0 0 0),$combatAttacker)
  $launches+=,[ordered]@{value=192;position=(V $position);velocity=(V $velocity);tip=$blocks[192].ProjectileTipOffset;bounds=@((V $b.Min),(V $b.Max));wall=$wall;result=$(if($p){[ordered]@{position=(V $p.Position);velocity=(V $p.Velocity);incendiary=$p.IsIncendiary;stop=[int]$p.ProjectileStoppedAction}}else{$null})}
 }
}
$doc=[ordered]@{format='WEAPON-AIM24/1';assemblies=$hashes;scope='Unmodified Bow/Crossbow/Musket.OnAim with actual inventory, DamageActiveTool, FireProjectile, Arrow.OnFiredAsProjectile, terrain and owner launch checks, queued audio, first/third person orders, ShowAimingSights, stats and musket particle construction. Controlled creature model eye, clock, normalized center ray; direct OnAim calls (including explicit timeout probes), not ComponentPlayer scheduler. No physical input, drawing/framebuffer or audio-device claim.';dt=$dt;traces=$rows;launches=$launches}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 35 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$rows.Count;frames=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;launches=$launches.Count}) -Depth 8))
