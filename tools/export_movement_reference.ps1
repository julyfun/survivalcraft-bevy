# Execute original 2.4.40.8 locomotion and rigid-body methods, no copied physics equations.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory,[switch]$Shapes,[switch]$SetupOnly,[switch]$LevelSpeedCases)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
if(!$OutputDirectory){$OutputDirectory=Join-Path $root $(if($Shapes){'tests/fixtures/shapes24'}else{'tests/fixtures/movement24'})}
if (!$PackageDirectory) {$PackageDirectory=(Get-AppxPackage -Name 20961CandyRufusGames.Survivalcraft2).InstallLocation}
$runtime=Join-Path $root 'target/reference-runtime'
New-Item -ItemType Directory -Path $runtime,$OutputDirectory -Force | Out-Null
$hashes=[ordered]@{}
foreach($name in @('Engine.dll','EntitySystem.dll','Survivalcraft.exe')) {
 $bytes=[IO.File]::ReadAllBytes((Join-Path $PackageDirectory $name));$hashes[$name]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
 $runtimeAssembly=Join-Path $runtime $name
 # Reusing a setup in this process must not overwrite its already loaded DLL.
 if(!(Test-Path $runtimeAssembly)-or(Get-FileHash $runtimeAssembly).Hash.ToLowerInvariant()-cne$hashes[$name]){[IO.File]::WriteAllBytes($runtimeAssembly,$bytes)}
}
if($hashes['Survivalcraft.exe'] -ne '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'){throw 'Wrong reference game version'}
$engine=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'Engine.dll'))
$entities=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'EntitySystem.dll'))
$game=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'Survivalcraft.exe'))
$flags=[Reflection.BindingFlags]'Instance,Public,NonPublic'
$sf=[Reflection.BindingFlags]'Static,Public,NonPublic'
function New-ObjectOf([string]$name){[Activator]::CreateInstance($game.GetType($name,$true))}
function New-Blank([string]$name){[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($game.GetType($name,$true))}
function Set-Field($obj,[string]$name,$value){
 $type=$obj.GetType();while($type){$field=$type.GetField($name,$flags);if($field){$field.SetValue($obj,$value);return};$type=$type.BaseType};throw "Missing field $name"
}
function Set-Property($obj,[string]$name,$value){$type=$obj.GetType();while($type){$p=$type.GetProperty($name,($flags -bor [Reflection.BindingFlags]::DeclaredOnly));if($p -and $p.GetSetMethod($true)){$p.SetValue($obj,$value);return};$type=$type.BaseType};throw "Missing setter $name"}
$v3=$engine.GetType('Engine.Vector3',$true);$v2=$engine.GetType('Engine.Vector2',$true)
function Vec3([single]$x,[single]$y,[single]$z){[Activator]::CreateInstance($v3,@($x,$y,$z))}
function Vec2([single]$x,[single]$y){[Activator]::CreateInstance($v2,@($x,$y))}
$converters=$engine.GetType('Engine.Serialization.HumanReadableConverter',$true).GetField('m_humanReadableConvertersByType',$sf).GetValue($null)
$engine.GetType('Engine.Serialization.TypeCache',$true).GetField('m_rescanAssemblies',$sf).SetValue($null,$false)
foreach($name in @('String','Boolean','Int32','Single','Vector3','Enum')){
 $type=$engine.GetType("Engine.Serialization.${name}HumanReadableConverter",$true)
 foreach($a in $type.GetCustomAttributes($false)){if($a.GetType().FullName -eq 'Engine.Serialization.HumanReadableConverterAttribute'){
  $converter=[Activator]::CreateInstance($type);foreach($key in $a.Types){$converters[$key]=$converter}
 }}
}
$manager=$game.GetType('Game.BlocksManager',$true);$bt=$game.GetType('Game.Block',$true);$ft=$game.GetType('Game.FluidBlock',$true)
$blocks=[Array]::CreateInstance($bt,1024);$fluids=[Array]::CreateInstance($ft,1024)
$data=[IO.File]::ReadAllText((Join-Path $root 'assets/imported/BlocksData.txt'))
foreach($line in ($data.Split("`n")|Select-Object -Skip 1)){
 $name=$line.Split(';')[0].Trim();if(!$name){continue};$type=$game.GetType("Game.$name");if(!$type -or $type.IsAbstract){continue}
 $index=$type.GetField('Index',$sf);if(!$index){continue};$id=[int]$index.GetValue($null)
 $blocks[$id]=[Activator]::CreateInstance($type);Set-Field $blocks[$id] 'BlockIndex' $id
 if($ft.IsAssignableFrom($type)){$fluids[$id]=$blocks[$id]}
}
for($i=0;$i -lt 1024;$i++){if(!$blocks[$i]){$blocks[$i]=$blocks[0]}}
$manager.GetField('m_blocks',$sf).SetValue($null,$blocks);$manager.GetField('m_fluidBlocks',$sf).SetValue($null,$fluids)
$manager.GetMethod('LoadBlocksData',$sf).Invoke($null,@($data))|Out-Null
if($Shapes){
 . (Join-Path $PSScriptRoot 'reference_shapes.ps1')
 Initialize-ReferenceShapes
 if(!$SetupOnly){Export-ReferenceShapes (Join-Path $OutputDirectory 'shapes.json')}
}
# Omit sound I/O only; do not replace/patch any locomotion, collision or integration method.
foreach($b in $blocks){$b.DefaultSoundMaterialName=''}
[xml]$db=Get-Content (Join-Path $root 'assets/imported/Database.xml') -Raw
$byGuid=@{};foreach($n in $db.SelectNodes('//*[@Guid]')){$byGuid[$n.Guid]=$n}
function Parameters($node){$out=[ordered]@{};if($node.InheritanceParent){$out=Parameters $byGuid[$node.InheritanceParent]};foreach($p in $node.SelectNodes('Parameter')){$out[$p.Name]=$p.Value};return $out}
$player=$db.SelectSingleNode('//EntityTemplate[@Name="Player"]')
$profile=[ordered]@{body=(Parameters $player.SelectSingleNode('MemberComponentTemplate[@Name="Body"]'));locomotion=(Parameters $player.SelectSingleNode('MemberComponentTemplate[@Name="Locomotion"]'))}
$normal=$game.GetType('Game.ComponentLocomotion',$true).GetMethod('NormalMovement',$flags)
if($SetupOnly){return}
$cases=@(
 @{name='standing';ticks=60;walk=@(0,0);jump=-1;obstacles=@()},
 @{name='walk_forward';ticks=60;walk=@(1,0);jump=-1;obstacles=@()},
 @{name='walk_backward';ticks=60;walk=@(0,-1);jump=-1;obstacles=@()},
 @{name='jump_flat';ticks=90;walk=@(0,0);jump=1;obstacles=@()},
 @{name='step_one_no_jump';ticks=90;walk=@(1,0);jump=-1;obstacles=,@(2,65,-2,6,65,2,3)},
 @{name='jump_one';ticks=90;walk=@(1,0);jump=10;obstacles=,@(2,65,-2,6,65,2,3)},
 @{name='jump_two';ticks=90;walk=@(1,0);jump=10;obstacles=,@(2,65,-2,6,66,2,3)},
 @{name='head_bump';ticks=90;walk=@(0,0);jump=1;obstacles=,@(-1,67,-1,1,67,1,3)},
 @{name='snow_step';ticks=60;walk=@(1,0);jump=-1;obstacles=,@(2,65,-2,6,65,2,61)},
 @{name='jump_one_touching';ticks=90;walk=@(1,0);jump=5;start_x=1.75;obstacles=,@(2,65,-2,6,65,2,3)},
 @{name='jump_one_late';ticks=90;walk=@(1,0);jump=25;obstacles=,@(2,65,-2,6,65,2,3)},
 @{name='jump_one_negative';ticks=90;walk=@(1,0);jump=10;offset=-17;obstacles=,@(2,65,-2,6,65,2,3)},
 @{name='jump_one_z';ticks=90;walk=@(0,1);jump=10;obstacles=,@(-2,65,-6,2,65,-2,3)},
 @{name='walk_diagonal';ticks=60;walk=@(1,1);jump=-1;obstacles=@()},
 @{name='stop_on_ice';ticks=120;walk=@(1,0);stop_tick=60;floor_id=62;jump=-1;obstacles=@()},
 @{name='air_jump_ignored';ticks=90;walk=@(0,0);jump=1;jump_extra=@(5);obstacles=@()},
 @{name='jump_one_boundary';ticks=90;walk=@(1,0);jump=10;offset=14;obstacles=,@(2,65,-2,6,65,2,3)}
)
$output=@()
if($Shapes){
 $cases=@()
 foreach($v in @(52,(52 -bor (1 -shl 14)))) {
  $cases+=@{name="slab_$v";ticks=90;walk=@(1,0);jump=-1;obstacles=,@(2,65,-2,8,65,2,$v)}
 }
 for($d=0;$d -lt 24;$d++) {
  $v=49 -bor ($d -shl 14)
  $cases+=@{name="stairs_$d";ticks=120;walk=@(1,0);jump=-1;obstacles=,@(2,65,-2,8,65,2,$v)}
 }
 # A second stair one metre higher exercises both half-metre rises, not just a single edge.
 $cases+=@{name='staircase_ascending';ticks=120;walk=@(1,0);jump=-1;obstacles=@(@(2,65,-2,2,65,2,(49 -bor (3 -shl 14))),@(3,65,-2,3,65,2,3),@(3,66,-2,3,66,2,(49 -bor (3 -shl 14))),@(4,65,-2,8,66,2,3))}
}
if($LevelSpeedCases){
 . (Join-Path $PSScriptRoot 'export_level_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
 # Its shared setup re-enters this script with -SetupOnly; restore this outer mode.
 $LevelSpeedCases=$true
 Setup-Level;$cases=@()
 foreach($lv in @(1,15,21)){foreach($stamina in @(1,.5)){
  Set-LevelContext $false $lv $stamina 2 0
  $speed=$level.CalculateSpeedFactor($null)
  $cases+=@{name="level-$lv-stamina-$stamina";ticks=180;walk=@(0,1);jump=-1;obstacles=@();speed=$speed;level=$lv;stamina=$stamina}
 }}
}
foreach($case in $cases){
 $offset=if($case.ContainsKey('offset')){[int]$case.offset}else{0}
 $floorId=if($case.ContainsKey('floor_id')){[int]$case.floor_id}else{3}
 $terrain=New-ObjectOf 'Game.Terrain';$sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 for($cx=-2;$cx -le 3;$cx++){for($cz=-2;$cz -le 2;$cz++){
  $c=$terrain.AllocateChunk($cx,$cz);$c.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')
  for($x=0;$x -lt 16;$x++){for($z=0;$z -lt 16;$z++){$c.SetCellValueFast($x,64,$z,$floorId)}}
 }}
 foreach($box in $case.obstacles){for($x=$box[0];$x -le $box[3];$x++){for($y=$box[1];$y -le $box[4];$y++){for($z=$box[2];$z -le $box[5];$z++){$terrain.SetCellValueFast($x+$offset,$y,$z,$box[6])}}}}
 $body=New-ObjectOf 'Game.ComponentBody';$loco=New-ObjectOf 'Game.ComponentLocomotion';$creature=New-Blank 'Game.ComponentCreature';$level=New-Blank 'Game.ComponentLevel'
 Set-Property $level 'SpeedFactor' $(if($case.ContainsKey('speed')){[single]$case.speed}else{[single]1})
 Set-Property $creature 'ComponentBody' $body;Set-Property $creature 'ComponentLocomotion' $loco
 $sounds=New-Blank 'Game.ComponentCreatureSounds';$materials=New-Blank 'Game.SubsystemSoundMaterials';Set-Field $materials 'm_subsystemTerrain' $sub
 Set-Field $sounds 'm_componentCreature' $creature;Set-Field $sounds 'm_subsystemSoundMaterials' $materials;Set-Property $creature 'ComponentCreatureSounds' $sounds
 $bodies=New-ObjectOf 'Game.SubsystemBodies';$moving=New-Blank 'Game.SubsystemMovingBlocks';$mf=$moving.GetType().GetField('m_movingBlockSets',$flags);$mf.SetValue($moving,[Activator]::CreateInstance($mf.FieldType))
 $time=New-Blank 'Game.SubsystemTime';$fluid=New-Blank 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub
 Set-Field $body 'm_subsystemTerrain' $sub;Set-Field $body 'm_subsystemTime' $time;Set-Field $body 'm_subsystemBodies' $bodies;Set-Field $body 'm_subsystemMovingBlocks' $moving;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid
 $box=$profile.body.BoxSize.Split(',');$air=$profile.body.AirDrag.Split(',');$drag=$profile.body.WaterDrag.Split(',')
 Set-Property $body 'BoxSize' (Vec3 $box[0] $box[1] $box[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $drag[0] $drag[1]);Set-Property $body 'Mass' ([single]$profile.body.Mass);Set-Property $body 'Density' ([single]$profile.body.Density)
 Set-Property $body 'MaxSmoothRiseHeight' ([single]$profile.body.MaxSmoothRiseHeight);$body.IsSmoothRiseEnabled=$true;$body.IsGravityEnabled=$true
 $startX=if($case.ContainsKey('start_x')){[single]$case.start_x}else{[single]0.5}
 $body.Position=Vec3 ($startX+$offset) 65 .5;$body.Rotation=[Activator]::CreateInstance($engine.GetType('Engine.Quaternion'),@([single]0,[single]0,[single]0,[single]1))
 Set-Property $body 'StandingOnValue' $floorId
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' $bodies
 Set-Field $loco 'm_componentCreature' $creature;Set-Field $loco 'm_componentLevel' $level;Set-Field $loco 'm_subsystemNoise' $noise
 foreach($name in @('WalkSpeed','JumpSpeed','CreativeFlySpeed','AccelerationFactor','InAirWalkFactor','SwimSpeed','FlySpeed')){Set-Property $loco $name ([single]$profile.locomotion[$name])}
 Set-Field $loco 'm_minFrictionFactor' ([single]0)
 $rows=@();$dt=[single](1.0/30.0)
 for($tick=1;$tick -le $case.ticks;$tick++){
  $walking=if($case.ContainsKey('stop_tick') -and $tick -gt $case.stop_tick){@(0,0)}else{$case.walk}
  $loco.WalkOrder=Vec2 $walking[0] $walking[1];$loco.JumpOrder=if($tick -eq $case.jump -or ($case.ContainsKey('jump_extra') -and $case.jump_extra -contains $tick)){[single]1}else{[single]0}
  try{$normal.Invoke($loco,@($dt))|Out-Null;$body.Update($dt)}catch{throw "$($case.name) tick $tick : $($_.Exception.ToString())"}
  $rows+=,[ordered]@{tick=$tick;position=@($body.Position.X,$body.Position.Y,$body.Position.Z);velocity=@($body.Velocity.X,$body.Velocity.Y,$body.Velocity.Z);standing=$body.StandingOnValue}
 }
 $output+=,[ordered]@{name=$case.name;offset=$offset;ticks=$case.ticks;walk=$case.walk;jump_tick=$case.jump;start_x=$startX;floor_id=$floorId;stop_tick=$(if($case.ContainsKey('stop_tick')){[int]$case.stop_tick}else{[int]$case.ticks});jump_extra=@($case.jump_extra|Where-Object{$null -ne $_});obstacles=@($case.obstacles);frames=$rows;speed=$(if($case.ContainsKey('speed')){$case.speed}else{1});level=$case.level;stamina=$case.stamina}
 Write-Host "Exported original movement $($case.name)"
}
$hashes['BlocksData.txt']=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root 'assets/imported/BlocksData.txt')))).ToLowerInvariant()
$hashes['Database.xml']=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root 'assets/imported/Database.xml')))).ToLowerInvariant()
$ruleIds=if($Shapes){@(0,2,3,8,49,52,61,62)}else{@(0,2,3,8,61,62)}
$rules=@();foreach($id in $ruleIds){$rules+=,[ordered]@{id=$id;collidable=$blocks[$id].IsCollidable;friction=$blocks[$id].FrictionFactor;no_smooth_rise=$blocks[$id].NoSmoothRise}}
$scope=if($LevelSpeedCases){'Original CalculateSpeedFactor + NormalMovement + ComponentBody.Update; levels 1/15/21, stamina 1/.5, bare male, stone floor, no fluids/dynamic bodies/crouch'}else{'Original NormalMovement + ComponentBody.Update; male template, SpeedFactor=1, no fluid/dynamic bodies/crouch, sound output silenced'}
$result=[ordered]@{initial_standing='floor block, zero velocity';blocks=$rules;format='M24/1';version='2.4.40.8';command='pwsh -File tools/export_movement_reference.ps1';assemblies=$hashes;dt=[single](1./30.);profile=$profile;scope=$scope;cases=$output}
$json=ConvertTo-Json -InputObject $result -Depth 30
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),$json)

$raw=[IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json'))
$manifest=[ordered]@{format='M24/1';version='2.4.40.8';file='reference.json';sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($raw)).ToLowerInvariant();cases=$output.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;assemblies=$hashes}
if($Shapes){$manifest['shapes_sha256']=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'shapes.json')))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
if($LevelSpeedCases){
 $ci=ConvertFrom-Json -InputObject $json -AsHashtable
 foreach($c in $ci.cases){$c.frames=@($c.frames|Where-Object{$_.tick-in@(1,2,5,10,30,60,90,120,150,180)})}
 [IO.File]::WriteAllText((Join-Path $OutputDirectory 'ci.json'),(ConvertTo-Json $ci -Depth 30 -Compress))
}
