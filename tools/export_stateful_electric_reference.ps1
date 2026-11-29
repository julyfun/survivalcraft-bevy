[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/stateful-electric-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Gates')
$ids=@(184,146)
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

function Point($p){[Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]$p[0],[int]$p[1],[int]$p[2]))}
function Persistent($c,$p){$v=$c.ReadPersistentVoltage((Point $p));if($null-eq$v){return $null};return [BitConverter]::SingleToInt32Bits([single]$v)}
function Saved($c){$v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$et.GetMethod('Save',$flags).Invoke($c,(,$v))|Out-Null;return [string]$v['VoltagesByCell']}
function Reload($text){
 $c=Circuit;$p=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($p.GetType().GetField('m_subsystems',$flags).FieldType)
 foreach($sub in @($exSub,$c.SubsystemTime,$exAudio)){$subs.Add($sub);Set-Field $sub 'm_project' $p};Set-Field $p 'm_subsystems' $subs;Set-Field $c 'm_project' $p
 $v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$v['VoltagesByCell']=[string]$text;$et.GetMethod('Load',$flags).Invoke($c,(,$v))|Out-Null;return $c
}
function Views($node){return ,@(0..5|ForEach-Object{[BitConverter]::SingleToInt32Bits([single]$node.GetOutputVoltage($_))})}
function Link($node,$other,$face,$port=0,$otherPort=1){
 $link=New-ObjectOf 'Game.ElectricConnection';$link.ConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),[int]$port);$link.NeighborConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),[int]$otherPort);$link.NeighborElectricElement=$other;$link.ConnectorFace=[int]$face;$link.NeighborConnectorFace=0;$node.Connections.Add($link)
}
$directions=@();foreach($m in 0..5){foreach($r in 0..3){foreach($f in 0..5){$v=$et.GetMethod('GetConnectorDirection',$sf).Invoke($null,@([int]$m,[int]$r,[int]$f));$directions+=,$(if($null-eq$v){$null}else{[int]$v})}}}
foreach($id in $ids){foreach($data in 0..23){foreach($seed in @($null,0,7,-15,'negative-zero')){
 $c=Circuit;$value=[int]($id-bor($data-shl14));$exTerrain.SetCellValueFast(0,65,0,$value)
 $initial=if($null-eq$seed){$null}elseif($seed-eq'negative-zero'){[BitConverter]::Int32BitsToSingle([int]::MinValue)}else{[single]([single]$seed/15)}
 if($null-ne$initial){$c.WritePersistentVoltage((Point @(0,65,0)),$initial)}
 $node=$blocks[$id].CreateElectricElement($c,$value,0,65,0);$before=Views $node;$frames=@()
 foreach($step in 0..127){
  # Ordered connections deliberately include duplicate local ports and excluded links.
  $levels=@();$node.Connections.Clear()
  foreach($d in 0..4){
   $local=@(0..5|Where-Object{($null-ne($dir=$et.GetMethod('GetConnectorDirection',$sf).Invoke($null,@([int]($data-shr2),[int]($data-band3),[int]$_))))-and([int]$dir-eq$d)})
   if(!$local.Count){continue};$face=[int]$local[0]
   $level=if($step-lt64){if(($step-shr($d%3))-band1){15}else{0}}else{($step*7+$d*11)-band15}
   $present=($step-lt96)-or(($step+$d)%4-ne0)
   if(!$present){continue}
   foreach($duplicate in 0..1){
    if($duplicate-eq0-and$step%5-ne0){continue};$l=if($duplicate-eq0){15-$level}else{$level}
    $sourceValue=[int](138-bor((15-$l)-shl14));$sx=4+$levels.Count;$exTerrain.SetCellValueFast($sx,65,1,$sourceValue);$source=$blocks[138].CreateElectricElement($c,$sourceValue,$sx,65,1)
    if($source.GetOutputVoltage(0)-ne[single]([single]$l/15)){throw "Input declaration mismatch"};Link $node $source $face;$levels+=,@($face,$l,0,1)
   }
  }
  # A high excluded Output/Input connection must have no effect.
  $sourceValue=[int]138;$sx=4+$levels.Count;$exTerrain.SetCellValueFast($sx,65,1,$sourceValue);$source=$blocks[138].CreateElectricElement($c,$sourceValue,$sx,65,1);Link $node $source 0 1 0;$levels+=,@(0,15,1,0)
  $changed=$node.Simulate();$frames+=,[ordered]@{step=$step;links=$levels;changed=$changed;outputs=(Views $node);persistent=(Persistent $c @(0,65,0))}
 }
 $save=Saved $c;$reload=Reload $save;$exTerrain.SetCellValueFast(0,65,0,$value);$again=$blocks[$id].CreateElectricElement($reload,$value,0,65,0)
 $traces+=,[ordered]@{id=$id;data=$data;initial_bits=$(if($null-eq$initial){$null}else{[BitConverter]::SingleToInt32Bits([single]$initial)});before=$before;frames=$frames;saved=$save;reload_outputs=(Views $again);reload_persistent=(Persistent $reload @(0,65,0))}
}}}
# Original dictionary enumeration, slot reuse, duplicate load, signed zero and 501-entry limit.
$persistence=@();$c=Circuit
foreach($i in 0..505){$c.WritePersistentVoltage((Point @($i,65,0)),[single]($i%16/15))}
foreach($name in @('full','remove','reuse','overwrite')){
 if($name-eq'remove'){foreach($i in @(2,4,0)){(Read-Field $c 'm_persistentElementsVoltages').Remove((Point @($i,65,0)))|Out-Null}}
 if($name-eq'reuse'){foreach($i in @(700,701,702)){$c.WritePersistentVoltage((Point @($i,65,0)),[single]1)}}
 if($name-eq'overwrite'){$c.WritePersistentVoltage((Point @(3,65,0)),[single]0)}
 $persistence+=,[ordered]@{name=$name;saved=(Saved $c);count=(Read-Field $c 'm_persistentElementsVoltages').Count}
}
foreach($text in @('0,65,0,-0;1,65,0,-1;0,65,0,0.46666667;','0,65,0,-0;','')){$c=Reload $text;$persistence+=,[ordered]@{name='load';input=$text;saved=(Saved $c);bits=(Persistent $c @(0,65,0));count=(Read-Field $c 'm_persistentElementsVoltages').Count}}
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
foreach($id in $ids){foreach($seed in @($null,0,7,15,-15,'negative-zero')){foreach($third in @($false,$true)){
 Initialize-ReferenceExplosions
 foreach($x in @(-1,0,1)){foreach($z in @(-1,0,1)){$chunk=$exTerrain.AllocateChunk([int]$x,[int]$z);$chunk.AreBehaviorsNotified=$true;$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
 $c=Circuit;$points=[Collections.Generic.List[object]]::new();$initial=[Collections.Generic.List[int]]::new();$wire=[int](133-bor(16-shl14))
 foreach($p in @(@(0,65,0),@(-1,65,0),@(-2,65,0),@(1,65,0),@(2,65,0),@(0,65,-1),@(0,65,-2))){$points.Add($p)}
 foreach($v in @([int]($id-bor(16-shl14)),$wire,[int](141-bor(8-shl14)),$wire,[int](141-bor(8-shl14)),$wire,[int](139-bor(4-shl14)))){$initial.Add($v)}
 if($id-eq184){$points.Add(@(0,65,1));$initial.Add($wire);$points.Add(@(0,65,2));$initial.Add([int](139-bor(4-shl14)));if($third){$points.Add(@(0,64,0));$initial.Add([int](138-bor(15-shl14)))}}
 elseif($third){$points.Add(@(0,65,1));$initial.Add($wire);$points.Add(@(0,65,2));$initial.Add([int](141-bor(8-shl14)))}
 foreach($i in 0..($points.Count-1)){$p=$points[$i];$exTerrain.SetCellValueFast($p[0],($p[1]-1),$p[2],3);$exTerrain.SetCellValueFast($p[0],$p[1],$p[2],$initial[$i]);$c.OnElectricElementBlockGenerated($p[0],$p[1],$p[2])}
 $seedBits=$null;if($null-ne$seed){$voltage=if($seed-eq'negative-zero'){[BitConverter]::Int32BitsToSingle([int]::MinValue)}else{[single]([single]$seed/15)};$seedBits=[BitConverter]::SingleToInt32Bits([single]$voltage);$c.WritePersistentVoltage((Point @(0,65,0)),$voltage)}
 $frames=@()
 foreach($frame in 0..179){
  $actions=@()
  foreach($side in @(-2,2)){
   $period=if($side-eq2){6}else{10}
   if($frame-ge3-and$frame-lt90-and($frame%$period-eq3-or$frame%$period-eq5)){$node=$c.GetElectricElement($side,65,0,4);$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null;$c.OnElectricElementBlockModified($side,65,0);$actions+=,[ordered]@{op='toggle';cell=@($side,65,0)}}
  }
  if($third-and$frame-in@(15,35,50,70)){
   if($id-eq146){$node=$c.GetElectricElement(0,65,2,4);$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null;$c.OnElectricElementBlockModified(0,65,2);$actions+=,[ordered]@{op='toggle';cell=@(0,65,2)}}
   else{$v=$exTerrain.GetCellValue(0,64,0)-bxor(15-shl14);$exTerrain.SetCellValueFast(0,64,0,$v);$c.OnElectricElementBlockModified(0,64,0);$actions+=,[ordered]@{op='write';cell=@(0,64,0);value=$v}}
  }
  if($frame-in@(40,55)){$v=if($frame-eq40){0}else{$wire};$exTerrain.SetCellValueFast(1,65,0,$v);$c.OnElectricElementBlockModified(1,65,0);$actions+=,[ordered]@{op='write';cell=@(1,65,0);value=$v}}
  if($id-eq146-and$third-and$frame-in@(80,85)){$v=if($frame-eq80){0}else{$wire};$exTerrain.SetCellValueFast(0,65,1,$v);$c.OnElectricElementBlockModified(0,65,1);$actions+=,[ordered]@{op='write';cell=@(0,65,1);value=$v}}
  if($frame-eq100){$node=$c.GetElectricElement(0,65,0,4);$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null;$c.OnElectricElementBlockModified(0,65,0);$actions+=,[ordered]@{op='rotate';cell=@(0,65,0)}}
  if($frame-eq120){$c.OnElectricElementBlockGenerated(0,65,0);$actions+=,[ordered]@{op='generated';cell=@(0,65,0)}}
  # Last notification wins, including a generated event after a modification.
  if($frame-in@(130,140)){if($frame-eq130){$c.OnElectricElementBlockModified(0,65,0);$c.OnElectricElementBlockGenerated(0,65,0);$op='modified-generated'}else{$c.OnElectricElementBlockGenerated(0,65,0);$c.OnElectricElementBlockModified(0,65,0);$op='generated-modified'};$actions+=,[ordered]@{op=$op;cell=@(0,65,0)}}
  $before=@($points|ForEach-Object{$exTerrain.GetCellValue($_[0],$_[1],$_[2])});$c.Update([single](1./30.));$values=@($points|ForEach-Object{$exTerrain.GetCellValue($_[0],$_[1],$_[2])})
  foreach($i in 0..($points.Count-1)){if($before[$i]-ne$values[$i]){$p=$points[$i];$c.OnElectricElementBlockModified($p[0],$p[1],$p[2])}}
  $views=@();foreach($node in @((Read-Field $c 'm_electricElements').Keys)){$cells=@();foreach($cf in $node.CellFaces){$cells+=,@($cf.X,$cf.Y,$cf.Z,$cf.Face)};$views+=,[ordered]@{cells=$cells;outputs=(Views $node);connections=$node.Connections.Count}}
  $frames+=,[ordered]@{frame=$frame;actions=$actions;step=$c.CircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int]$et.GetField('SimulatedElectricElements',$sf).GetValue($null);values=$values;nodes=$views;persistent=(Persistent $c @(0,65,0))}
 }
 $networks+=,[ordered]@{id=$id;seed_bits=$seedBits;third=$third;points=@($points.ToArray());initial=@($initial.ToArray());dt=[single](1./30.);frames=$frames;saved=(Saved $c)}
}}}

$doc=[ordered]@{format='STATEFUL-ELECTRIC24/1';assemblies=$hashes;scope='Unmodified original assembly execution on the host CLR: ordered declared connections, constructor/per-face output, Counter/SRLatch Simulate, actual SubsystemElectricity Save/Load and dictionary slot reuse. Geometry/ports/placement/rotation from original blocks. No source trace in production.';ids=$ids;directions=$directions;ports=$ports;traces=$traces;shapes=$gateShapes;placements=$placements;rotations=$rotations;persistence=$persistence;networks=$networks}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 40 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();port_queries=18432;trace_courses=$traces.Count;trace_frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;shapes=48;vertices=$vertexCount;rays=1152;placements=$placements.Count;rotations=$rotations.Count;persistence_queries=$persistence.Count;networks=$networks.Count;network_frames=($networks|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
