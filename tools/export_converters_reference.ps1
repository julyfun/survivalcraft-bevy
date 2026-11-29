[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/converters-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Gates')
$ids=@(180,181)
$et=$game.GetType('Game.SubsystemElectricity',$true)
$cfType=$game.GetType('Game.CellFace',$true)
function CF($x,$y,$z,$face){[Activator]::CreateInstance($cfType,@([int]$x,[int]$y,[int]$z,[int]$face))}
function Circuit {
 $c=New-ObjectOf 'Game.SubsystemElectricity'
 Set-Property $c 'SubsystemTerrain' $exSub
 Set-Property $c 'SubsystemTime' (New-Blank 'Game.SubsystemTime')
 Set-Property $c 'SubsystemAudio' $exAudio
 return $c
}
foreach($id in $ids){
 if((Read-Field $blocks[$id] 'm_modelName')-ne'Models/Gates'){throw 'Unexpected gate source model'}
 $blocks[$id].Initialize()
}
$hashes['Models/Gates.bin']=(Get-FileHash (Join-Path $root 'assets/imported/Models/Gates.bin')).Hash.ToLowerInvariant()

$null=$exTerrain.AllocateChunk(0,0)
$ports=@();$traces=@()
foreach($id in $ids){foreach($data in 0..255){
 $value=[int]($id-bor($data-shl14));$p=@()
 foreach($mount in 0..5){foreach($face in 0..5){$v=$blocks[$id].GetConnectorType($exSub,$value,$mount,$face,0,65,0);$p+=,$(if($null-eq$v){$null}else{[int]$v})}}
 $ports+=,[ordered]@{id=$id;data=$data;ports=$p}
}}


function Views($node){return ,@(0..5|ForEach-Object{[BitConverter]::SingleToInt32Bits([single]$node.GetOutputVoltage($_))})}
function Link($node,$other,$face,$port=0,$otherPort=1){$l=New-ObjectOf 'Game.ElectricConnection';$l.ConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),[int]$port);$l.NeighborConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),[int]$otherPort);$l.NeighborElectricElement=$other;$l.ConnectorFace=[int]$face;$l.NeighborConnectorFace=0;$node.Connections.Add($l)}
foreach($id in $ids){foreach($data in 0..23){foreach($pattern in 0..1){
 $c=Circuit;$value=[int]($id-bor($data-shl14));$exTerrain.SetCellValueFast(0,65,0,$value);$node=$blocks[$id].CreateElectricElement($c,$value,0,65,0);$frames=@()
 foreach($step in 0..127){
  $links=@();$node.Connections.Clear()
  foreach($d in $(if($pattern-eq0){@(0,3,2,1,4)}else{@(4,1,2,3,0)})){
   $face=@(0..5|Where-Object{($null-ne($dir=$et.GetMethod('GetConnectorDirection',$sf).Invoke($null,@([int]($data-shr2),[int]($data-band3),[int]$_))))-and[int]$dir-eq$d})[0]
   if($step%11-eq0-or($step-ge96-and($step+$d)%3-eq0)){continue}
   $level=if($step-lt32){if(($step-shr($d%4))-band1){15}else{0}}else{($step*7+$d*3)-band15}
   foreach($dup in 0..1){if($dup-eq0-and$step%5-ne0){continue};$l=if($dup-eq0){15-$level}else{$level};$sx=4+$links.Count;$v=[int](138-bor((15-$l)-shl14));$exTerrain.SetCellValueFast($sx,65,1,$v);$source=$blocks[138].CreateElectricElement($c,$v,$sx,65,1);if($source.GetOutputVoltage(0)-ne[single]([single]$l/15)){throw 'Declared input mismatch'};Link $node $source $face;$links+=,@([int]$face,$l,0,1)}
  }
  $sx=4+$links.Count;$exTerrain.SetCellValueFast($sx,65,1,138);$source=$blocks[138].CreateElectricElement($c,138,$sx,65,1);Link $node $source 0 1 0;$links+=,@(0,15,1,0)
  $changed=$node.Simulate();$frames+=,[ordered]@{step=$step;links=$links;changed=$changed;outputs=(Views $node)}
 }
 $traces+=,[ordered]@{id=$id;data=$data;pattern=$pattern;frames=$frames}
}}}
$throughIds=@(153,154,155,223,243);$through=@();$packing=@();$wirePlacements=@()
foreach($id in $throughIds){foreach($data in 0..255){$v=[int]($id-bor($data-shl14));$p=@();$m=@();$t=@();foreach($f in 0..5){$m+=,$blocks[$id].GetConnectedWireFacesMask($v,$f);$t+=,$blocks[$id].GetFaceTextureSlot($f,$v);foreach($cf in 0..5){$port=$blocks[$id].GetConnectorType($exSub,$v,$f,$cf,0,65,0);$p+=,$(if($null-eq$port){$null}else{[int]$port})}};$through+=,[ordered]@{id=$id;data=$data;ports=$p;masks=$m;tiles=$t;connection_mask=$blocks[$id].GetConnectionMask($v)}}}
$wt=$game.GetType('Game.WireThroughBlock');foreach($data in @(0,1,2,3,31,255,262143)){foreach($face in -1..7){$next=[int]$wt.GetMethod('SetWiredFace',$sf).Invoke($null,@([int]$data,[int]$face));$packing+=,[ordered]@{data=$data;face=$face;next=$next;read=[int]$wt.GetMethod('GetWiredFace',$sf).Invoke($null,@($next))}}}
$miner=New-Blank 'Game.ComponentMiner';$creature=New-Blank 'Game.ComponentCreature';$human=New-Blank 'Game.ComponentHumanModel'
Set-Property $miner 'ComponentCreature' $creature;Set-Property $creature 'ComponentCreatureModel' $human
$gateShapes=@();$placements=@();$rotations=@();$boxCount=0;$vertexCount=0
foreach($id in $ids){
 $b=$blocks[$id];$variants=@()
 foreach($data in 0..23){
  $value=[int]($id-bor($data-shl14));$boxes=@();$mesh=(Read-Field $b 'm_blockMeshes')[$data]
  foreach($box in $b.GetCustomCollisionBoxes($exSub,$value)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z);$boxCount++}
  $vertices=@();foreach($v in $mesh.Vertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face);$vertexCount++}
  $rays=@();$faces=@()
  foreach($face in 0..5){
   $faces+=,$b.IsFaceTransparent($exSub,$face,$value)
   foreach($u in @([single]0.25,[single]0.75)){foreach($v in @([single]0.25,[single]0.75)){
    $p=@(@($u,$v,2),@(2,$u,$v),@($u,$v,-1),@(-1,$u,$v),@($u,2,$v),@($u,-1,$v))[$face]
    $d=@(@(0,0,-1),@(-1,0,0),@(0,0,1),@(1,0,0),@(0,-1,0),@(0,1,0))[$face]
    $ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 $p[0] $p[1] $p[2]),(Vec3 $d[0] $d[1] $d[2])))
    $arguments=[object[]]@($ray,$null,$value,$true,0,[Activator]::CreateInstance($engine.GetType('Engine.BoundingBox')))
    $distance=$b.GetType().GetMethod('Raycast').Invoke($b,$arguments)
    $rays+=,[ordered]@{start=$p;direction=$d;distance=$distance;box_index=$arguments[4]}
   }}
  }
  $variants+=,[ordered]@{data=$data;boxes=$boxes;vertices=$vertices;indices=@($mesh.Indices);transparent_faces=$faces;rays=$rays}
 }
 $gateShapes+=,[ordered]@{id=$id;kind=$b.GetType().Name;variants=$variants}
 foreach($data in @(0,3,31,255,2047)){foreach($face in 0..5){foreach($yaw in @(0,0.7,1.57079632679,3.14159265359,4.71238898038)){
  $q=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),[single]$yaw))
  Set-Field $human 'm_eyeRotation' $q
  $forward=$engine.GetType('Engine.Matrix').GetMethod('CreateFromQuaternion').Invoke($null,@($q)).Forward
  $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.CellFace=CF 8 65 8 $face
  $item=[int]($id-bor($data-shl14));$p=$b.GetPlacementValue($exSub,$miner,$item,$hit)
  $placements+=,[ordered]@{item=$item;face=$face;forward=@($forward.X,$forward.Y,$forward.Z);value=$p.Value}
 }}}
 foreach($data in @(0..23)+@(255,2047)){
  $value=[int]($id-bor($data-shl14));$p=CF 8 65 8 (($data-shr2)-band7)
  $exTerrain.SetCellValueFast(8,65,8,$value)
  # A declared valid CellFace lets malformed high mounting data retain its rotation test.
  $node=$b.CreateElectricElement($c,$value,8,65,8)
  $node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null
  $rotations+=,[ordered]@{value=$value;next=$exTerrain.GetCellValue(8,65,8)}
 }
}




foreach($id in $throughIds){foreach($data in @(0,3,31,255,2047)){foreach($face in 0..5){foreach($angles in @(@(0,0),@(0.7,0),@(1.57079632679,0),@(3.14159265359,0),@(4.71238898038,0),@(0,1.5),@(0,-1.5),@(0.785398163,0.615479709),@(0.785398163,-0.615479709))){
 $q=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromYawPitchRoll').Invoke($null,@([single]$angles[0],[single]$angles[1],[single]0));Set-Field $human 'm_eyeRotation' $q;$forward=$engine.GetType('Engine.Matrix').GetMethod('CreateFromQuaternion').Invoke($null,@($q)).Forward
 $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.CellFace=CF 8 65 8 $face;$item=[int]($id-bor($data-shl14));$placed=$blocks[$id].GetPlacementValue($exSub,$miner,$item,$hit)
 $wirePlacements+=,[ordered]@{item=$item;face=$face;forward=@($forward.X,$forward.Y,$forward.Z);value=$placed.Value}
}}}}
$networks=@()
foreach($wireId in $throughIds){foreach($axis in 0..2){foreach($mode in @('wire','colored','converters')){
 if($mode-ne'wire'-and$axis-ne0){continue}
 foreach($rotation in $(if($mode-ne'converters'){@(0)}else{@(0,1,2,3)})){
  Initialize-ReferenceExplosions;foreach($x in @(-1,0,1)){foreach($z in @(-1,0,1)){$ch=$exTerrain.AllocateChunk([int]$x,[int]$z);$ch.AreBehaviorsNotified=$true;$ch.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
  $c=Circuit;$points=[Collections.Generic.List[object]]::new();$initial=[Collections.Generic.List[int]]::new();$switches=@();$lamps=@()
  $points.Add(@(0,66,0));$wireValue=[int]($wireId-bor($axis-shl14));$initial.Add($wireValue)
  if($mode-eq'wire'){
   $n=@(@(0,0,1),@(1,0,0),@(0,1,0))[$axis];$face=@(0,1,4)[$axis];$opposite=@(2,3,5)[$axis]
   $points.Add(@($n[0],(66+$n[1]),$n[2]));$initial.Add([int](141-bor(($face-shl1)-shl14)));$switches+=,1
   $points.Add(@(-$n[0],(66-$n[1]),(-$n[2])));$initial.Add([int](139-bor($opposite-shl14)));$lamps+=,2
  }elseif($mode-eq'colored'){
   $points.Add(@(0,67,1));$initial.Add(141);$switches+=,1
   $points.Add(@(0,66,1));$initial.Add([int](133-bor((1-bor64-bor(3-shl7))-shl14)))
   $points.Add(@(0,66,-1));$initial.Add([int](133-bor((4-bor64-bor(9-shl7))-shl14)))
   $points.Add(@(0,67,-1));$initial.Add([int](139-bor(2-shl14)));$lamps+=,4
   $exTerrain.SetCellValueFast(0,67,0,3)
  }else{
   $points.Add(@(0,66,1));$initial.Add([int](180-bor($rotation-shl14)))
   $points.Add(@(0,66,-1));$initial.Add([int](181-bor((8-bor$rotation)-shl14)))
   foreach($p in @(@(0,67,1),@(1,66,1),@(0,65,1),@(-1,66,1))){$switches+=,$points.Count;$points.Add($p);$initial.Add(141)}
   foreach($p in @(@(0,67,-1),@(-1,66,-1),@(0,65,-1),@(1,66,-1))){$lamps+=,$points.Count;$points.Add($p);$initial.Add([int](139-bor(2-shl14)))}
  }
  foreach($i in 0..($points.Count-1)){$p=$points[$i];if($mode-eq'converters'-and$i-gt2){$exTerrain.SetCellValueFast($p[0],$p[1],0,3)};$exTerrain.SetCellValueFast($p[0],$p[1],$p[2],$initial[$i]);$c.OnElectricElementBlockGenerated($p[0],$p[1],$p[2])}
  $frames=@();$mask=0
  foreach($frame in 0..179){
   $actions=@();$wanted=$mask
   if($frame-ge5-and$frame-le75-and$frame%5-eq0){$n=[int]($frame/5);$wanted=($n-bxor($n-shr1))-band $(if($mode-ne'converters'){1}else{15})}
   if($frame-eq100){$wanted=0};if($frame-eq150){$wanted=if($mode-ne'converters'){1}else{15}}
   foreach($i in 0..($switches.Count-1)){if(($wanted-band(1-shl$i))-ne($mask-band(1-shl$i))){$p=$points[$switches[$i]];$face=if($mode-eq'wire'){@(0,1,4)[$axis]}else{0};$node=$c.GetElectricElement($p[0],$p[1],$p[2],$face);$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null;$c.OnElectricElementBlockModified($p[0],$p[1],$p[2]);$actions+=,[ordered]@{op='toggle';cell=$p}}};$mask=$wanted
   if($frame-in@(90,120)){$v=if($frame-eq90){3}else{$wireValue};$exTerrain.SetCellValueFast(0,66,0,$v);$c.OnElectricElementBlockModified(0,66,0);$actions+=,[ordered]@{op='write';cell=@(0,66,0);value=$v}}
   if($mode-eq'converters'-and$frame-eq140){foreach($i in @(1,2)){$p=$points[$i];$node=$c.GetElectricElement($p[0],$p[1],$p[2],$(if($i-eq1){0}else{2}));$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null;$c.OnElectricElementBlockModified($p[0],$p[1],$p[2]);$actions+=,[ordered]@{op='rotate';cell=$p}}}
   $before=@($points|ForEach-Object{$exTerrain.GetCellValue($_[0],$_[1],$_[2])});$c.Update([single](1./30.));$values=@($points|ForEach-Object{$exTerrain.GetCellValue($_[0],$_[1],$_[2])});foreach($i in 0..($points.Count-1)){if($before[$i]-ne$values[$i]){$p=$points[$i];$c.OnElectricElementBlockModified($p[0],$p[1],$p[2])}}
   $views=@();foreach($node in @((Read-Field $c 'm_electricElements').Keys)){$cells=@();foreach($cf in $node.CellFaces){$cells+=,@($cf.X,$cf.Y,$cf.Z,$cf.Face)};$views+=,[ordered]@{cells=$cells;outputs=(Views $node);connections=$node.Connections.Count}}
   $frames+=,[ordered]@{frame=$frame;mask=$mask;actions=$actions;step=$c.CircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int]$et.GetField('SimulatedElectricElements',$sf).GetValue($null);values=$values;nodes=$views}
  }
  $networks+=,[ordered]@{wire_id=$wireId;axis=$axis;mode=$mode;rotation=$rotation;points=@($points.ToArray());initial=@($initial.ToArray());switches=$switches;lamps=$lamps;dt=[single](1./30.);frames=$frames}
 }
}}}
$doc=[ordered]@{format='CONVERTERS24/1';assemblies=$hashes;scope='Unmodified original converter constructors/Simulate/GetOutputVoltage, through-wire blocks, geometry, placement and complete queued electric networks. Single-node ordered declared inputs are not scheduler performance evidence. Terrain callback contexts only; support loss is separately tested through normal production play.';ports=$ports;traces=$traces;through=$through;packing=$packing;wire_placements=$wirePlacements;shapes=$gateShapes;placements=$placements;rotations=$rotations;networks=$networks}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 40 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();port_queries=64512;wire_faces=7680;wire_textures=7680;packing=$packing.Count;wire_placements=$wirePlacements.Count;trace_courses=$traces.Count;trace_frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;shapes=48;vertices=$vertexCount;rays=1152;placements=$placements.Count;rotations=$rotations.Count;networks=$networks.Count;network_frames=($networks|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
