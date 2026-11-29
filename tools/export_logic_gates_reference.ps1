[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/logic-gates-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Gates')
$ids=@(140,137,143,156,134,135)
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
$truth=@();$c=Circuit;$null=$exTerrain.AllocateChunk(0,0)
foreach($id in $ids){
 $patterns=[Collections.Generic.List[object]]::new();$patterns.Add(@())
 foreach($a in 0..15){$patterns.Add(@($a));foreach($b in 0..15){$patterns.Add(@($a,$b))}}
 foreach($values in @(@(0,0,0),@(5,10,3),@(15,15,15),@(1,2,4))){$patterns.Add($values)}
 foreach($levels in $patterns){
  $gate=$blocks[$id].CreateElectricElement($c,($id-bor(17-shl14)),0,65,0)
  foreach($i in 0..($levels.Count-1)){
   if($levels.Count-eq0){break}
   $v=[int](138-bor((15-[int]$levels[$i])-shl14))
   $exTerrain.SetCellValueFast((4+$i),65,0,$v)
   $source=[Activator]::CreateInstance($game.GetType('Game.BatteryElectricElement'),@($c,(CF (4+$i) 65 0 4)))
   $link=New-ObjectOf 'Game.ElectricConnection'
   $link.ConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),0)
   $link.NeighborConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),1)
   $link.NeighborElectricElement=$source;$link.ConnectorFace=0;$link.NeighborConnectorFace=0
   $gate.Connections.Add($link)
  }
  $changed=$gate.Simulate();$output=$gate.GetOutputVoltage(0);$again=$gate.Simulate()
  $truth+=,[ordered]@{id=$id;inputs=@($levels);output=$output;changed=$changed;unchanged_next=(-not$again)}
 }
}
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
$networks=@()
foreach($id in $ids){
 Initialize-ReferenceExplosions
 foreach($x in @(-1,0,1)){foreach($z in @(-1,0,1)){
  $chunk=$exTerrain.AllocateChunk([int]$x,[int]$z);$chunk.AreBehaviorsNotified=$true;$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')
 }}
 foreach($x in -4..4){foreach($z in -4..4){$exTerrain.SetCellValueFast($x,64,$z,3)}}
 $c=Circuit;$wire=[int](133-bor(16-shl14))
 $points=@(@(0,65,0),@(0,65,1),@(0,65,2),@(0,65,-1),@(0,65,-2),@(1,65,0),@(2,65,0))
 $values=@(($id-bor(17-shl14)),$wire,(141-bor((8-bor(2-shl4))-shl14)),$wire,(141-bor((8-bor(5-shl4))-shl14)),$wire,(139-bor(4-shl14)))
 if($id-eq140){
  # NOT has one lateral input: floor rotation zero takes +Z and emits -Z.
  $values=@(($id-bor(16-shl14)),$wire,(141-bor((8-bor(2-shl4))-shl14)),$wire,(139-bor(4-shl14)),0,0)
 }
 $initial=@($values)
 foreach($i in 0..($points.Count-1)){$p=$points[$i];$exTerrain.SetCellValueFast($p[0],$p[1],$p[2],[int]$values[$i]);if($exTerrain.GetCellValue($p[0],$p[1],$p[2])-ne$values[$i]){throw 'Source cell write was not allocated'};if($values[$i]-ne0){$c.OnElectricElementBlockGenerated($p[0],$p[1],$p[2])}}
 $frames=@()
 foreach($frame in 0..119){
  $action=$null;$at=if($id-eq140){4}else{6}
  if($frame-in@(3,20,35,50)){
   $index=if($frame-in@(3,35)-or$id-eq140){2}else{4};$p=$points[$index]
   $node=$c.GetElectricElement($p[0],$p[1],$p[2],4)
   if($null-eq$node){throw 'Missing source switch'}
   $node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null
   $c.OnElectricElementBlockModified($p[0],$p[1],$p[2]);$action='switch'+$index
  }
  if($frame-eq65){
   $node=$c.GetElectricElement(0,65,0,4);$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null
   $c.OnElectricElementBlockModified(0,65,0);$action='rotate'
  }
  if($frame-eq80){$exTerrain.SetCellValueFast(0,65,1,0);$c.OnElectricElementBlockRemoved(0,65,1);$action='cut'}
  if($frame-eq90){$exTerrain.SetCellValueFast(0,65,1,$wire);$c.OnElectricElementBlockAdded(0,65,1);$action='connect'}
  $p=$points[$at];$before=$exTerrain.GetCellValue($p[0],$p[1],$p[2]);$c.Update([single](1./30.))
  $values=@($points|ForEach-Object{$exTerrain.GetCellValue($_[0],$_[1],$_[2])})
  if($values[$at]-ne$before){$c.OnElectricElementBlockModified($p[0],$p[1],$p[2])}
  $nodes=@((Read-Field $c 'm_electricElements').Keys);$views=@()
  foreach($node in $nodes){
   $locations=@();foreach($cf in $node.CellFaces){$locations+=,@($cf.X,$cf.Y,$cf.Z,$cf.Face)}
   $views+=,[ordered]@{cells=$locations;output=$node.GetOutputVoltage(0);connections=$node.Connections.Count}
  }
  if($frame-eq0-and$nodes.Count-lt5){throw 'Incomplete original gate network'}
  $frames+=,[ordered]@{frame=$frame;action=$action;step=$c.CircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int]$et.GetField('SimulatedElectricElements',$sf).GetValue($null);values=$values;nodes=$views}
 }
 $networks+=,[ordered]@{id=$id;points=$points;initial=$initial;dt=[single](1./30.);frames=$frames}
}
$doc=[ordered]@{format='LOGIC-GATES24/1';assemblies=$hashes;scope='Unmodified original six gate Simulate methods with explicit battery connections; original gate models/collision, placement/rotation and complete terrain-backed networks. Controlled inputs and next-frame lamp notifications; transport/native rendering are separate.';ids=$ids;truth=$truth;shapes=$gateShapes;placements=$placements;rotations=$rotations;networks=$networks}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 35 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();truth_queries=$truth.Count;shapes=144;boxes=$boxCount;vertices=$vertexCount;rays=3456;placements=$placements.Count;rotations=$rotations.Count;networks=$networks.Count;network_frames=720}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
