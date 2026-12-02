[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/presentation-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
# CPU execution of unmodified 2.4.40.8 methods. No renderer/device or method patches.
$human=Parameters $player.SelectSingleNode('MemberComponentTemplate[@Name="HumanModel"]')
$kinds=@('Block','BasePumpkinBlock','ChristmasTreeBlock','DeciduousLeavesBlock','CottonBlock','DoorBlock','FlowerBlock','FurnitureBlock','LightbulbBlock','PistonHeadBlock','RyeBlock','ShadowBlock','TallGrassBlock')
$shadows=@();$types=@();$shadowCases=@();$seen=@{}
foreach($i in 0..1023){
 $b=$blocks[$i];$kind=$b.GetType().GetMethod('GetShadowStrength').DeclaringType.Name;$ki=[Array]::IndexOf($kinds,$kind)
 if($ki-lt0){throw "Unhandled shadow implementation $kind"}
 $shadows+=,[int]$b.DefaultShadowStrength;$types+=,$ki
 if(!$seen.ContainsKey($kind)){
  $seen[$kind]=$true
  foreach($d in @(0..31)+@(63,127,128,255,4095,4096,8192,12288,16384,28672,262143)){
   $value=$i-bor($d-shl14);$shadowCases+=,@($value,$b.GetShadowStrength($value))
  }
 }
}
$meta=[ordered]@{shadow=$shadows;kind=$types}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'vertex-light24.json'),(ConvertTo-Json $meta -Depth 5 -Compress))
$vertexCases=@();$lt=New-ObjectOf 'Game.Terrain';foreach($x in -1..1){foreach($z in -1..1){$null=$lt.AllocateChunk($x,$z)}}
$gen=New-Blank 'Game.BlockGeometryGenerator';Set-Field $gen 'Terrain' $lt
foreach($face in 0..5){foreach($v in @(@(8,90,8),@(0,90,0),@(16,90,16))){foreach($pattern in 0..3){
 $edits=@();foreach($dx in -1..0){foreach($dy in -1..0){foreach($dz in -1..0){
  $j=($dx+1)*4+($dy+1)*2+$dz+1;$light=($j*3+$pattern*5)%16
  $id=if($pattern-eq0){0}elseif($pattern-eq1-and$j%3-eq0){3}elseif($pattern-eq2){12}else{0}
  $val=$id-bor($light-shl10);$lt.SetCellValueFast($v[0]+$dx,$v[1]+$dy,$v[2]+$dz,$val)
  $edits+=,@($dx,$dy,$dz,$val)
 }}}
 $method=$gen.GetType().GetMethod("CalculateVertexLightFace$face",$flags)
 $level=$method.Invoke($gen,@([int]$v[0],[int]$v[1],[int]$v[2]))
 $vertexCases+=,[ordered]@{face=$face;point=$v;edits=$edits;level=$level}
}}}
$lt.SetCellValueFast(8,80,8,3)
$subsets=[Array]::CreateInstance($game.GetType('Game.TerrainGeometrySubset'),6)
foreach($face in 0..5){$subsets[$face]=New-ObjectOf 'Game.TerrainGeometrySubset'}
$white=$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)
$gen.GenerateCubeVertices($blocks[3],3,8,80,8,$white,$subsets)
$cube=@();foreach($face in 0..5){
 $subset=$subsets[$face];$verts=@();$inds=@()
 for($i=0;$i-lt$subset.Vertices.Count;$i++){$v=$subset.Vertices.Array[$i];$verts+=,@(($v.X-8),($v.Y-80),($v.Z-8))}
 for($i=0;$i-lt$subset.Indices.Count;$i++){$inds+=,[int]$subset.Indices.Array[$i]}
 $cube+=,[ordered]@{face=$face;vertices=$verts;indices=$inds}
}
$lt.Dispose()
$traces=@();foreach($case in @(
 @{name='walk';v=@(0,0,3.1)},@{name='level15';v=@(0,0,3.968)},@{name='strafe';v=@(3.1,0,0)},
 @{name='stop';v=@(0,0,3.1);stop=$true},@{name='fly';v=@(0,0,8);fly=$true},@{name='ladder';v=@(0,2,0);ladder=59},
 @{name='platform';v=@(3,0,0);platform=@(3,0,0)},@{name='threshold';v=@(.5,0,0)},@{name='slip';v=@(0,0,0);slip=3}
)){
 Setup-Footsteps;Set-Field $footModel 'm_walkAnimationSpeed' ([single]$human.WalkAnimationSpeed);Set-Field $footModel 'm_walkBobHeight' ([single]$human.WalkBobHeight)
 Set-Property $body 'BoxSize' (Vec3 .5 1.77 .5);$body.Position=Vec3 .5 65 .5
 $body.Rotation=[Activator]::CreateInstance($engine.GetType('Engine.Quaternion'),@([single]0,[single]0,[single]0,[single]1))
 (Read-Field $exAudio 'm_listenerPositions').Clear();$frames=@();$dt=[single](1./60.)
 foreach($tick in 1..120){
  $v=if($case.stop-and$tick-gt60){@(0,0,0)}else{$case.v};$platform=if($case.platform){$case.platform}else{@(0,0,0)}
  Footstep-Context @{position=@(.5,65,.5);standing=3;depth=0;fluid=0;ladder=$case.ladder;wetness=0;cell=0}
  $body.Velocity=Vec3 $v[0] $v[1] $v[2];Set-Property $body 'StandingOnVelocity' (Vec3 $platform[0] $platform[1] $platform[2])
  Set-Property $footLocomotion 'IsCreativeFlyEnabled' ([bool]$case.fly);Set-Property $footLocomotion 'SlipSpeed' $(if($case.ContainsKey('slip')){[Nullable[single]][single]$case.slip}else{$null})
  Set-Field $clock 'm_gameTimeDelta' $dt;$footModel.Update($dt)
  $eye=$footModel.GetType().GetMethod('CalculateEyePosition',$flags).Invoke($footModel,@())
  $frames+=,[ordered]@{velocity=$v;platform=$platform;phase=$footModel.MovementAnimationPhase;bob=$footModel.Bob;eye=(V $eye)}
 }
 $traces+=,[ordered]@{name=$case.name;dt=$dt;flying=[bool]$case.fly;ladder=($null-ne$case.ladder);slip=$case.slip;frames=$frames}
}
$torchCases=@();$torch=New-ObjectOf 'Game.SubsystemTorchBlockBehavior';$parts=New-ObjectOf 'Game.SubsystemParticles';Set-Field $torch 'm_subsystemParticles' $parts
foreach($value in @(31,(31-bor(1-shl14)),(31-bor(2-shl14)),(31-bor(3-shl14)),(31-bor(4-shl14)),132)){
 $torch.OnBlockAdded($value,0,0,65,0)
 foreach($pool in (Read-Field $torch 'm_particleSystemsByCell').Values){$torchCases+=,[ordered]@{value=$value;position=(V (Read-Field $pool 'm_position'));size=(Read-Field $pool 'm_size');distance=(Read-Field $pool 'm_maxVisibilityDistance')}}
 $torch.OnBlockRemoved($value,0,0,65,0)
 if((Read-Field $parts 'm_particleSystems').Count-ne0){throw 'Original torch removal did not unregister immediately'}
}
$out=[ordered]@{format='PRESENTATION24/1';assemblies=$hashes;walk_animation_speed=[single]$human.WalkAnimationSpeed;walk_bob_height=[single]$human.WalkBobHeight;shadow_cases=$shadowCases;vertices=$vertexCases;cube=$cube;traces=$traces;torches=$torchCases}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json $out -Depth 20 -Compress))
foreach($trace in $traces){$samples=@();for($i=0;$i-lt$trace.frames.Count;$i++){if(($i+1)-in@(1,2,8,16,32,60,61,64,80,120)){$sample=[ordered]@{tick=$i+1};foreach($key in $trace.frames[$i].Keys){$sample[$key]=$trace.frames[$i][$key]};$samples+=,$sample}};$trace.Remove('frames');$trace['samples']=$samples}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'ci.json'),(ConvertTo-Json $out -Depth 20 -Compress))
Write-Host "Executed original: $($vertexCases.Count) vertex lights, $($shadowCases.Count) shadows, $($traces.Count) human eye traces; player bob $($human.WalkBobHeight), cadence $($human.WalkAnimationSpeed)"
