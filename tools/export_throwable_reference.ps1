[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/throwable-reference'),[switch]$SetupOnly)
$throwSetupOnly=$SetupOnly.IsPresent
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
 foreach($p in @(@('m_subsystemProjectiles',$aimProjectile),@('m_subsystemAudio',$exAudio),@('m_random',$aimRandom))){Set-Field $aimBehavior $p[0] $p[1]}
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
 return [ordered]@{abort=$abort;value=$combatInventory.GetSlotValue(0);count=$combatInventory.GetSlotCount(0);poke=$combatMiner.PokingPhase;random=$aimRandom.State;projectiles=$projectiles;sounds=(Queued-Sounds);messages=@((Read-Field $combatMessages 'm_messages')|ForEach-Object{$_.LabelWidget.Text});hand=$aimModel.AimHandAngleOrder;offset=(V $aimModel.InHandItemOffsetOrder);rotation=(V $aimModel.InHandItemRotationOrder);first_offset=(V $aimFirst.ItemOffsetOrder);first_rotation=(V $aimFirst.ItemRotationOrder);sights_visible=$aimSights.IsSightsVisible;sights_direction=(V (Read-Field $aimSights 'm_sightsDirection'));impulse=(V (Read-Field $aimBody 'm_totalImpulse'));particles=@((Read-Field $combatParticles 'm_particleSystems').Keys|ForEach-Object{$_.GetType().Name});ranged_attacks=$combatAttacker.PlayerStats.RangedAttacks}
}

if($throwSetupOnly){return}
$cases=@();$families=@()
foreach($id in 0..1023){if($blocks[$id].Behaviors.Contains('ThrowableBlockBehavior')){$families+=$id}}
foreach($id in $families){foreach($creative in @($false,$true)){foreach($seed in @(0,42,-9217)){foreach($phase in @('InProgress','Completed','Cancelled')){
 $cases+=@{name="$id-$creative-$seed-$phase";weapon='Throwable';value=$id;seed=$seed;creative=$creative;states=@($phase);times=@(123.25)}
}}}}
foreach($id in $families){foreach($name in @('hold-release','blocked','moving-weak','moving-strong','large-eye','oblique','empty','packed')){
 $c=@{name="$id-$name";weapon='Throwable';value=$id;states=@('InProgress','InProgress','Completed');times=@(100.,100.5,100.6)}
 switch($name){'blocked'{$c.wall=$true};'moving-weak'{$c.strength=.7;$c.velocity=@(2,-1,3)};'moving-strong'{$c.strength=1.8;$c.velocity=@(-3,2,-1)};'large-eye'{$c.eye=@(1048576.5,1024.62,-1048576.5)};'oblique'{$c.direction=@(.6,.3,-.8)};'empty'{$c.empty=$true};'packed'{$c.value=$id-bor(12-shl10)-bor(37-shl14)}}
 $cases+=$c
}}
$rows=@();$dt=[single](1./30.)
foreach($case in $cases){
 if(!$case.velocity){$case.velocity=@(0,0,0)};if(!$case.strength){$case.strength=1};$case.player=$true
 Aim-Setup $case
 if($case.empty){$combatInventory.RemoveSlotItems(0,1)|Out-Null}
 if($case.eye){Set-Field $aimModel 'm_eyePosition' (Vec3 $case.eye[0] $case.eye[1] $case.eye[2])}
 $direction=if($case.direction){Vec3 $case.direction[0] $case.direction[1] $case.direction[2]}else{Vec3 0 0 -1}
 $direction=$engine.GetType('Engine.Vector3').GetMethod('Normalize',[type[]]@($engine.GetType('Engine.Vector3'))).Invoke($null,@($direction))
 $initial=Aim-Snapshot $false;$frames=@()
 for($i=0;$i-lt$case.states.Count;$i++){
  Set-Field $clock 'm_gameTime' ([double]$case.times[$i]);Set-Field $clock 'm_gameTimeDelta' $dt;Set-Property $navInfo 'TotalElapsedGameTime' ([double]$case.times[$i]);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $aimSights.Update($dt);$aimFirst.ItemOffsetOrder=Vec3 0 0 0;$aimFirst.ItemRotationOrder=Vec3 0 0 0
  $ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@($aimModel.EyePosition,$direction))
  $state=[Enum]::Parse($game.GetType('Game.AimState'),$case.states[$i]);$abort=$aimBehavior.OnAim($ray,$combatMiner,$state)
  $frames+=,[ordered]@{state=$case.states[$i];time=$case.times[$i];snapshot=(Aim-Snapshot $abort)}
 }
 $b=$aimBody.BoundingBox
 $context=[ordered]@{crouch=$aimBody.CrouchFactor;immersion=$aimBody.ImmersionFactor;strength=$combatAttacker.ComponentLevel.StrengthFactor;velocity=(V $aimBody.Velocity);eye=(V $aimModel.EyePosition);right=(V $aimBody.Matrix.Right);up=(V $aimBody.Matrix.Up);direction=(V $direction)}
 $rows+=,[ordered]@{case=(Ordered-NavCase $case);context=$context;tip=$blocks[$case.value-band1023].ProjectileTipOffset;owner_bounds=@((V $b.Min),(V $b.Max));initial=$initial;frames=$frames}
}
$doc=[ordered]@{format='THROWABLE24/1';assemblies=$hashes;scope='Unmodified Throwable.OnAim with actual original inventory, FireProjectile, owner launch and terrain checks, Random.Vector3, Poke, audio, first/third-person orders, aiming sights and ranged stats. Declared ray/clock, strength and body velocity; no native input or framebuffer claim. Bomb/Fireworks special update behaviors are outside this parent OnAim scope.';dt=$dt;traces=$rows}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 35 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();families=$families.Count;traces=$rows.Count;frames=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
