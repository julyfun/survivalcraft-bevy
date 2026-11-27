[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/ladders24'),[string]$ShapesOutput,[string]$FacesOutput,[switch]$SetupOnly,[switch]$ReuseFaces)
$laddersSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraModels @('WoodenLadder','IronLadder') -ExtraOnly
foreach($id in @(59,213)){$blocks[$id].Initialize()}
function Setup-LadderMotion {
 Setup-Footsteps 42 $false
 $info=New-ObjectOf 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$settings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),'Creative');Set-Property $info 'WorldSettings' $settings
 Set-Field $footLocomotion 'm_componentCreature' $footCreature;Set-Field $footLocomotion 'm_subsystemTime' $clock;Set-Field $footLocomotion 'm_subsystemTerrain' $exSub;Set-Field $footLocomotion 'm_subsystemGameInfo' $info
 Set-Field $footLocomotion 'm_subsystemNoise' (Read-Field $footModel 'm_subsystemNoise')
 $level=New-Blank 'Game.ComponentLevel';Set-Property $level 'SpeedFactor' ([single]1);Set-Field $footLocomotion 'm_componentLevel' $level
 foreach($key in @('WalkSpeed','JumpSpeed','CreativeFlySpeed','AccelerationFactor','InAirWalkFactor','SwimSpeed','FlySpeed','LadderSpeed','TurnSpeed','LookSpeed')){Set-Property $footLocomotion $key ([single]$profile.locomotion[$key])}
 $body.IsGravityEnabled=$true;$body.IsGroundDragEnabled=$true;$body.IsWaterDragEnabled=$true
 (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add((Vec3 .5 66.5 .5))
}
if($laddersSetupOnly){return}
Setup-LadderMotion
$ladderShapeProfiles=@();$placements=@();$miner=New-Blank 'Game.ComponentMiner'
foreach($id in @(59,213)){
 $b=$blocks[$id];$meshes=Read-Field $b 'm_blockMeshesByData';$variants=@()
 foreach($d in 0..4){
  $v=$id-bor($d-shl14);$boxes=@();foreach($box in $b.GetCustomCollisionBoxes($exSub,$v)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)}
  $vertices=@();$indices=@();if($d-lt4){$m=$meshes[$d];foreach($p in $m.Vertices){$vertices+=,@($p.Position.X,$p.Position.Y,$p.Position.Z,$p.TextureCoordinates.X,$p.TextureCoordinates.Y,[int]$p.Face)};$indices=@($m.Indices)}
  $faces=@();foreach($face in 0..5){$faces+=,$b.IsFaceTransparent($exSub,$face,$v)}
  $variants+=,[ordered]@{boxes=$boxes;vertices=$vertices;painted_uv=@();indices=$indices;transparent_faces=$faces}
 }
 $ladderShapeProfiles+=,[ordered]@{id=$id;kind='ladder';full_block=0;full_paintable=$false;variants=$variants}
 foreach($data in @(0,1,3,17,262143)){foreach($face in 0..5){
  $hit=[Activator]::CreateInstance($game.GetType('Game.TerrainRaycastResult'));$hit.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@(0,65,0,$face))
  $input=$id-bor($data-shl14);$placed=$b.GetPlacementValue($exSub,$miner,$input,$hit)
  $placements+=,[ordered]@{item=$input;face=$face;value=$placed.Value}
 }}
}
if(!$ShapesOutput){$ShapesOutput=Join-Path $root 'src/data/ladder-shapes24.json'}
[IO.File]::WriteAllText($ShapesOutput,(ConvertTo-Json -InputObject $ladderShapeProfiles -Depth 20 -Compress))
# Execute every original face getter over every packed data value; encode exact periods.
if(!$FacesOutput){$FacesOutput=Join-Path $root 'src/data/face-transparency24.json'}
if($ReuseFaces){
 $faceProfiles=ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($FacesOutput))
}else{
Add-Type -TypeDefinition @'
public static class OriginalFaceGetters {
 public static ushort[] Probe<T>(System.Func<T,int,int,bool> getter,T terrain,int id) {
  var a=new ushort[262144];for(int i=0;i<a.Length;i++)for(int face=0;face<6;face++){try{if(getter(terrain,face,id|(i<<14)))a[i]|=(ushort)(1<<face);}catch(System.IndexOutOfRangeException){a[i]|=(ushort)(1<<(face+6));}}
  for(int n=1;n<=a.Length;n*=2){bool ok=true;for(int i=n;i<a.Length;i++)if(a[i]!=a[i%n]){ok=false;break;}if(ok){var r=new ushort[n];System.Array.Copy(a,r,n);return r;}}
  throw new System.Exception("No getter period");
 }
}
'@
$faceProfiles=@();$delegateType=[Func``4].MakeGenericType($game.GetType('Game.SubsystemTerrain'),[int],[int],[bool]);$probe=[OriginalFaceGetters].GetMethod('Probe').MakeGenericMethod(@($game.GetType('Game.SubsystemTerrain')))
foreach($id in 0..1023){if($blocks[$id].BlockIndex-ne$id){continue};Write-Host "Executing all face getters for block $id";$getter=$blocks[$id].GetType().GetMethod('IsFaceTransparent',$flags).CreateDelegate($delegateType,$blocks[$id]);$period=$probe.Invoke($null,@($getter,$exSub,[int]$id));$runs=[Collections.Generic.List[object]]::new();$start=0;for($i=1;$i-le$period.Length;$i++){if($i-eq$period.Length-or$period[$i]-ne$period[$start]){$runs.Add(@($i,[int]$period[$start]));$start=$i}};$faceProfiles+=,[ordered]@{id=$id;period=$period.Length;runs=@($runs.ToArray())}}
if(!$FacesOutput){$FacesOutput=Join-Path $root 'src/data/face-transparency24.json'}
[IO.File]::WriteAllText($FacesOutput,(ConvertTo-Json -InputObject $faceProfiles -Depth 12 -Compress))
}
$cases=@();foreach($id in @(59,213)){foreach($face in 0..3){
 $delta=@(@(0,0,1),@(1,0,0),@(0,0,-1),@(-1,0,0))[$face]
 $cases+=@{name="attach-$id-face-$face";cell=($id-bor($face-shl14));standing=3;collision=$delta;ticks=25}
 $cases+=@{name="wrong-direction-$id-face-$face";cell=($id-bor($face-shl14));standing=3;collision=@((-$delta[0]),0,(-$delta[2]));ticks=8}
}}
$cases+=@(
 @{name='airborne-attach';cell=59;standing=$null;ticks=25},
 @{name='ladder-zero-speed';cell=59;standing=$null;speed=0;ticks=8},
 @{name='ladder-remove';cell=59;standing=$null;remove=12;ticks=30},
 @{name='jump-off';cell=59;standing=$null;jump=8;yaw=3.141592653589793;ticks=30},
 @{name='creative-exit';cell=213;standing=$null;fly=8;ticks=25},
 @{name='stun-recovery';cell=59;standing=$null;stun=.1;ticks=25},
 @{name='normal-jump';cell=0;standing=3;jump=1;ticks=8},
 @{name='normal-large-collision';cell=0;standing=3;collision=@(0,3.00001,0);ticks=8},
 @{name='normal-equal-collision';cell=0;standing=3;collision=@(0,3,0);ticks=8},
 @{name='normal-jump-and-collision';cell=0;standing=3;jump=1;collision=@(0,-4,0);ticks=8},
 @{name='ice-slip';cell=0;standing=62;ticks=15},
 @{name='sub-quarter-friction';cell=0;standing=3;friction=.24999;ticks=15},
 @{name='quarter-friction';cell=0;standing=3;friction=.25;ticks=15},
 @{name='cooldown-exact';cell=59;standing=$null;activation=.2;time=.16666666666666666;ticks=8}
)
$output=@();$dt=[single](1./30.)
foreach($case in $cases){
 Setup-LadderMotion
 if($case.ContainsKey('speed')){Set-Property $footLocomotion 'LadderSpeed' ([single]$case.speed)}
 if($case.stun){$footLocomotion.StunTime=[single]$case.stun}
 if($case.activation){Set-Field $footLocomotion 'm_ladderActivationTime' ([double]$case.activation)}
 $oldFriction=$blocks[3].FrictionFactor;if($case.ContainsKey('friction')){$blocks[3].FrictionFactor=[single]$case.friction}
 $time=if($case.ContainsKey('time')){[double]$case.time}else{[double]0};$frames=@()
 foreach($tick in 1..$case.ticks){
  $time+=[double]$dt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt
  $cell=if($case.ContainsKey('remove')-and$tick-ge$case.remove){0}else{[int]$case.cell}
  $body.Position=Vec3 .37 65 .63;$body.Velocity=Vec3 .1 -.2 .3;Set-Property $body 'StandingOnValue' $(if($null-ne$case.standing){[Nullable[int]][int]$case.standing}else{$null})
  $collision=if($case.collision){$case.collision}else{@(0,0,0)};Set-Property $body 'CollisionVelocityChange' (Vec3 $collision[0] $collision[1] $collision[2])
  $yaw=if($case.yaw){[single]$case.yaw}else{[single]0};$body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),$yaw))
  $exTerrain.SetCellValueFast(0,65,0,$cell);$footLocomotion.WalkOrder=Vec2 .2 .8;$jump=$case.jump-eq$tick;$footLocomotion.JumpOrder=[single][int]$jump;$footLocomotion.IsCreativeFlyEnabled=[bool]($case.fly-and$tick-ge$case.fly)
  (Read-Field $exAudio 'm_queuedSounds').Clear();$footLocomotion.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;cell=$cell;standing=$case.standing;position=(V $body.Position);input_velocity=@([single]0.1,[single](-.2),[single]0.3);collision=$collision;yaw=$yaw;jump=$jump;flying=$footLocomotion.IsCreativeFlyEnabled;friction=$(if($null-ne$case.standing){$blocks[([int]$case.standing-band1023)].FrictionFactor}else{0});velocity=(V $body.Velocity);ladder=$footLocomotion.LadderValue;activation=(Read-Field $footLocomotion 'm_ladderActivationTime');slip=$footLocomotion.SlipSpeed;stun=$footLocomotion.StunTime;gravity=$body.IsGravityEnabled;ground_drag=$body.IsGroundDragEnabled;water_drag=$body.IsWaterDragEnabled;sounds=(Queued-Sounds)}
 }
 $blocks[3].FrictionFactor=$oldFriction
 $output+=,[ordered]@{name=$case.name;initial_activation=[double]$case.activation;initial_stun=[single]$case.stun;speed=$footLocomotion.LadderSpeed;walk=@([single]0.2,[single]0.8);dt=$dt;frames=$frames}
 Write-Host "Executed original locomotion Update $($case.name)"
}
$hashes['Database.xml']=(Get-FileHash (Join-Path $root 'assets/imported/Database.xml')).Hash.ToLowerInvariant()
foreach($name in @('WoodenLadder','IronLadder')){$hashes["Models/$name.bin"]=(Get-FileHash (Join-Path $root "assets/imported/Models/$name.bin")).Hash.ToLowerInvariant()}
$doc=[ordered]@{format='LADDERS24/1';assemblies=$hashes;scope='Unmodified original LadderBlock.Initialize/GetCustomCollisionBoxes/GetPlacementValue/IsFaceTransparent and ComponentLocomotion.Update/NormalMovement/LadderMovement. Controlled body inputs, ordinary creature, SpeedFactor=1; original material/audio selection, no device or complete player-controller claim.';profile=$profile;shapes=$ladderShapeProfiles;placements=$placements;face_profiles=$faceProfiles;cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='LADDERS24/1';assemblies=$hashes;cases=$cases.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;face_getter_calls=($faceProfiles.Count*262144L*6);placements=$placements.Count;shapes_sha256=(Get-FileHash $ShapesOutput).Hash.ToLowerInvariant();faces_sha256=(Get-FileHash $FacesOutput).Hash.ToLowerInvariant();sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
