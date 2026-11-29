[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/delay-gates-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Gates')
$ids=@(145,224)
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
$ports=@();$setters=@();$traces=@();$cacheQueries=@()
foreach($id in $ids){foreach($data in 0..255){
 $value=[int]($id-bor($data-shl14));$p=@()
 foreach($mount in 0..5){foreach($face in 0..5){$v=$blocks[$id].GetConnectorType($exSub,$value,$mount,$face,0,65,0);$p+=,$(if($null-eq$v){$null}else{[int]$v})}}
 $ports+=,[ordered]@{id=$id;data=$data;ports=$p}
}}
$type=$game.GetType('Game.AdjustableDelayGateBlock')
foreach($data in @(0,3,16,31,255,8191,262143)){foreach($requested in @(-1,0,1,7,20,80,255,256,300)){
 $next=[int]$type.GetMethod('SetDelay',$sf).Invoke($null,@([int]$data,[int]$requested));$read=[int]$type.GetMethod('GetDelay',$sf).Invoke($null,@($next))
 $setters+=,[ordered]@{data=$data;requested=$requested;next=$next;delay=$read}
}}
function Attach($node,$other){
 $link=New-ObjectOf 'Game.ElectricConnection';$link.ConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),0);$link.NeighborConnectorType=[Enum]::ToObject($game.GetType('Game.ElectricConnectorType'),1);$link.NeighborElectricElement=$other;$link.ConnectorFace=2;$link.NeighborConnectorFace=0;$node.Connections.Add($link)
}
function Parent-Chain($c,[int]$count){
 $first=$null;$last=$null
 foreach($n in 0..($count-1)){
  if($count-eq0){break};$node=$blocks[145].CreateElectricElement($c,[int](145-bor(16-shl14)),(8+$n),65,0)
  if($null-eq$first){$first=$node};if($null-ne$last){Attach $last $node};$last=$node
 };return $first
}
foreach($id in $ids){foreach($parameter in $(if($id-eq145){@(0,1,2,3)}else{@(0,1,2,7,20,80,255)})){foreach($burst in @($false,$true)){
 $c=Circuit;$data=if($id-eq145){16}else{16-bor($parameter-shl5)};$value=[int]($id-bor($data-shl14));$exTerrain.SetCellValueFast(0,65,0,$value);$node=$blocks[$id].CreateElectricElement($c,$value,0,65,0)
 $parent=if($id-eq145){Parent-Chain $c $parameter}else{$null};$frames=@()
 foreach($step in 0..649){
  Set-Property $c 'CircuitStep' ([int]$step)
  $level=if($burst-and$step-lt430){($step*7)-band15}elseif($step-lt2){0}elseif($step-lt12){15}elseif($step-lt25){7}elseif($step-lt40){8}elseif($step-lt55){1}elseif($step-lt100){0}else{15}
  $sourceValue=[int](138-bor((15-$level)-shl14));$exTerrain.SetCellValueFast(4,65,0,$sourceValue)
  $source=$blocks[138].CreateElectricElement($c,$sourceValue,4,65,0);$node.Connections.Clear();Attach $node $source;if($null-ne$parent){Attach $node $parent}
  $changed=$node.Simulate();$history=Read-Field $node 'm_voltagesHistory';$entries=@();foreach($at in @($history.Keys|Sort-Object)){$entries+=,@([int]$at,[single]$history[$at])}
  $frames+=,[ordered]@{step=$step;input=$level;delay=$node.DelaySteps;output=$node.GetOutputVoltage(0);changed=$changed;last=(Read-Field $node 'm_lastStoredVoltage');history=$entries}
 }
 $traces+=,[ordered]@{id=$id;parameter=$parameter;value=$value;burst=$burst;frames=$frames}
}}}
foreach($count in 0..3){$c=Circuit;$node=$blocks[145].CreateElectricElement($c,[int](145-bor(16-shl14)),0,65,0);$parent=Parent-Chain $c $count;if($null-ne$parent){Attach $node $parent}
 foreach($step in @(0,1,49,50,51,52,100,101,102,155)){
  Set-Property $c 'CircuitStep' ([int]$step);if($step-eq49){$node.Connections.Clear()};$delay=$node.DelaySteps
  $cacheQueries+=,[ordered]@{initial_parents=$count;step=$step;delay=$delay;last_calculation=(Read-Field $node 'm_lastDelayCalculationStep')}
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
$scenes=@();foreach($n in 1..4){foreach($gap in @($false,$true)){$scenes+=,@{id=145;count=$n;gap=$gap;delay=0;frames=450}}};foreach($delay in @(0,1,7,20,80,255)){$scenes+=,@{id=224;count=1;gap=$false;delay=$delay;frames=180}}
foreach($scene in $scenes){
 Initialize-ReferenceExplosions
 foreach($x in @(-1,0,1)){foreach($z in @(-1,0,1)){$chunk=$exTerrain.AllocateChunk([int]$x,[int]$z);$chunk.AreBehaviorsNotified=$true;$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
 $c=Circuit;$points=[Collections.Generic.List[object]]::new();$initial=[Collections.Generic.List[int]]::new();$wire=[int](133-bor(16-shl14))
 $points.Add(@(0,65,2));$initial.Add([int](141-bor(8-shl14)));$points.Add(@(0,65,1));$initial.Add($wire)
 $spacing=if($scene.gap){2}else{1};$last=0
 foreach($i in 0..($scene['count']-1)){
  $last=-$i*$spacing;$points.Add(@(0,65,$last));$initial.Add([int]($scene.id-bor((16-bor($scene.delay-shl5))-shl14)))
  if($scene.gap-and$i-lt$scene['count']-1){$points.Add(@(0,65,($last-1)));$initial.Add($wire)}
 }
 $points.Add(@(0,65,($last-1)));$initial.Add($wire);$points.Add(@(0,65,($last-2)));$initial.Add([int](139-bor(4-shl14)));$lamp=$points[$points.Count-1]
 foreach($i in 0..($points.Count-1)){$p=$points[$i];$exTerrain.SetCellValueFast($p[0],64,$p[2],3);$exTerrain.SetCellValueFast($p[0],65,$p[2],$initial[$i]);$c.OnElectricElementBlockGenerated($p[0],65,$p[2])}
 $frames=@()
 foreach($frame in 0..($scene.frames-1)){
  $action=$null;if($frame-in@(3,12,30,60,90)){$node=$c.GetElectricElement(0,65,2,4);$node.OnInteract((New-ObjectOf 'Game.TerrainRaycastResult'),$null)|Out-Null;$c.OnElectricElementBlockModified(0,65,2);$action='toggle'}
  $old=$exTerrain.GetCellValue(0,65,$lamp[2]);$c.Update([single](1./30.));$values=@($points|ForEach-Object{$exTerrain.GetCellValue($_[0],$_[1],$_[2])});if($old-ne$values[-1]){$c.OnElectricElementBlockModified(0,65,$lamp[2])}
  $views=@();foreach($node in @((Read-Field $c 'm_electricElements').Keys)){
   $cells=@();foreach($cf in $node.CellFaces){$cells+=,@($cf.X,$cf.Y,$cf.Z,$cf.Face)}
   $view=[ordered]@{cells=$cells;output=$node.GetOutputVoltage(0);connections=$node.Connections.Count}
   if($node-is[object]-and$node.GetType().Name-in@('DelayGateElectricElement','AdjustableDelayGateElectricElement')){$view['delay']=$node.DelaySteps;$view['history_count']=(Read-Field $node 'm_voltagesHistory').Count}
   $views+=,$view
  }
  $frames+=,[ordered]@{frame=$frame;action=$action;step=$c.CircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int]$et.GetField('SimulatedElectricElements',$sf).GetValue($null);values=$values;nodes=$views}
 }
 $networks+=,[ordered]@{id=$scene.id;count=$scene['count'];gap=$scene.gap;delay=$scene.delay;points=@($points.ToArray());initial=@($initial.ToArray());dt=[single](1./30.);frames=$frames}
}
$doc=[ordered]@{format='DELAY-GATES24/1';assemblies=$hashes;scope='Original per-step delay queries with declared battery inputs, predecessor cache, 300-entry history, port/packing/geometry queries and complete queued terrain networks. Single-node per-step probes are not scheduler performance evidence; full networks exercise original Update. No expected trace embedded in production.';ids=$ids;ports=$ports;setters=$setters;traces=$traces;cache=$cacheQueries;shapes=$gateShapes;placements=$placements;rotations=$rotations;networks=$networks}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 40 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();port_queries=18432;setters=$setters.Count;trace_courses=$traces.Count;trace_frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;cache_queries=$cacheQueries.Count;shapes=48;vertices=$vertexCount;rays=1152;placements=$placements.Count;rotations=$rotations.Count;networks=$networks.Count;network_frames=($networks|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
