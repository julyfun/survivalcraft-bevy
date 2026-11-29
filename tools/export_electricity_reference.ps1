[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/electricity-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
$et=$game.GetType('Game.SubsystemElectricity',$true)
$cfType=$game.GetType('Game.CellFace',$true)
function Cell-Face($x,$y,$z,$face){[Activator]::CreateInstance($cfType,@([int]$x,[int]$y,[int]$z,[int]$face))}
function Static-Field($type,$name){$f=$type.GetField($name,$sf);if(!$f){throw "Missing static $name"};return ,$f.GetValue($null)}
function New-Circuit {
 $c=New-ObjectOf 'Game.SubsystemElectricity'
 Set-Property $c 'SubsystemTerrain' $exSub
 Set-Property $c 'SubsystemTime' (New-Blank 'Game.SubsystemTime')
 Set-Property $c 'SubsystemAudio' $exAudio
 return $c
}
$script:circuit=New-Circuit
$ids=[ordered]@{}
foreach($name in @('WireBlock','BatteryBlock','LightbulbBlock','SwitchBlock','ButtonBlock','LedBlock','NotGateBlock','AndGateBlock','OrGateBlock','XorGateBlock','NandGateBlock','NorGateBlock')){
 $ids[$name]=[int](Static-Field ($game.GetType('Game.'+$name,$true)) 'Index')
}
$enums=[ordered]@{}
foreach($name in @('ElectricConnectorType','ElectricConnectorDirection')){
 $enum=[ordered]@{};$type=$game.GetType('Game.'+$name,$true)
 foreach($f in $type.GetFields($sf)){if($f.IsLiteral){$enum[$f.Name]=[int]$f.GetRawConstantValue()}}
 $enums[$name]=$enum
}
$paths=@()
foreach($p in (Static-Field $et 'm_connectionPathsTable')){
 $paths+=,$(if($null-eq$p){$null}else{@($p.NeighborOffsetX,$p.NeighborOffsetY,$p.NeighborOffsetZ,$p.NeighborFace,$p.ConnectorFace,$p.NeighborConnectorFace)})
}
if($paths.Count-ne120){throw 'Missing original connection paths'}
$directions=@();foreach($d in (Static-Field $et 'm_connectorDirectionsTable')){$directions+=,$(if($null-eq$d){$null}else{[int]$d})}
$faces=@();foreach($face in (Static-Field $et 'm_connectorFacesTable')){$faces+=[int]$face}
if($faces.Count-ne30-or$directions.Count-ne36){throw 'Missing original connector orientation tables'}
$wireType=$game.GetType('Game.WireBlock',$true)
$colors=@()
foreach($data in @(0,63,32767)){
 foreach($color in (@($null)+@(0..15))){
  $next=[int]$wireType.GetMethod('SetColor',$sf).Invoke($null,@([int]$data,$color))
  $value=[int]($ids.WireBlock-bor($next-shl14))
  $actual=$wireType.GetMethod('GetColor',$sf).Invoke($null,@($next))
  $colors+=,[ordered]@{data=$data;requested=$color;next=$next;color=$actual;mask=$blocks[$ids.WireBlock].GetConnectionMask($value)}
 }
}
$rows=[Collections.Generic.List[object]]::new()
foreach($name in $ids.Keys){
 $id=$ids[$name];$block=$blocks[$id]
 # All low-byte packed states, including invalid mounting faces, remain declared inputs.
 foreach($data in 0..255){
  $value=[int]($id-bor($data-shl14));$ports=@()
  foreach($mount in 0..5){foreach($connector in 0..5){
   $port=$block.GetConnectorType($exSub,$value,$mount,$connector,0,64,0)
   $ports+=,$(if($null-eq$port){$null}else{[int]$port})
  }}
  $row=[ordered]@{id=$id;data=$data;mask=$block.GetConnectionMask($value);ports=$ports}
  if($name-eq'WireBlock'){
   $row['wire_faces']=$wireType.GetMethod('GetWireFacesBitmask',$sf).Invoke($null,@($value))
   $connected=@();foreach($face in 0..5){$connected+=,$block.GetConnectedWireFacesMask($value,$face)};$row['connected']=$connected
  }
  $rows.Add($row)
 }
}
$clocks=@()
foreach($dt in @([single]0,[single]0.009999999,[single]0.01,[single](1./30.),[single]0.1,[single]1.)){
 $c=New-Circuit;$frames=@()
 foreach($tick in 1..120){$c.Update($dt);$frames+=,[ordered]@{tick=$tick;step=$c.CircuitStep;frame_start=$c.FrameStartCircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int](Static-Field $et 'SimulatedElectricElements')}}
 $clocks+=,[ordered]@{dt=$dt;frames=$frames}
}
$setters=@()
foreach($name in @('BatteryBlock','SwitchBlock','ButtonBlock')){
 $type=$game.GetType('Game.'+$name,$true)
 foreach($data in @(0,1,7,15,255,4095,65535)){
  foreach($level in -1..16){
   $next=[int]$type.GetMethod('SetVoltageLevel',$sf).Invoke($null,@([int]$data,[int]$level))
   $actual=[int]$type.GetMethod('GetVoltageLevel',$sf).Invoke($null,@($next))
   $setters+=,[ordered]@{name=$name;data=$data;requested=$level;next=$next;level=$actual}
  }
 }
}
$buttonTraces=@()
foreach($level in @(0,1,7,15)){
 $c=New-Circuit;$type=$game.GetType('Game.ButtonBlock',$true)
 $data=[int]$type.GetMethod('SetVoltageLevel',$sf).Invoke($null,@([int]4,[int]$level))
 $value=[int]($ids.ButtonBlock-bor($data-shl14));$cf=Cell-Face 0 64 0 4
 $button=[Activator]::CreateInstance($game.GetType('Game.ButtonElectricElement'),@($c,$cf,$value))
 $et.GetMethod('AddElectricElement',$flags).Invoke($c,@($button))|Out-Null
 $frames=@()
 foreach($tick in 0..35){
  Set-Property $c 'CircuitStep' ([int]$tick)
  $press=$tick-in@(0,1,3,10,11,12,25)
  if($press){$button.Press()}
  # Only run the original due queue, as the real scheduler does; do not poll every element.
  $future=Read-Field $c 'm_futureSimulateLists'
  $due=@();if($future.ContainsKey([int]$tick)){
   $due=@($future[[int]$tick].Keys);$future.Remove([int]$tick)|Out-Null
   Set-Field $c 'm_nextStepSimulateList' $null
   foreach($node in $due){$et.GetMethod('SimulateElectricElement',$flags).Invoke($c,@($node))|Out-Null}
  }
  $queued=@($future.Keys|Sort-Object)
  $frames+=,[ordered]@{tick=$tick;press=$press;voltage=$button.GetOutputVoltage(0);was_pressed=(Read-Field $button 'm_wasPressed');queued=$queued;due=$due.Count}
 }
 $buttonTraces+=,[ordered]@{level=$level;value=$value;frames=$frames}
}
$networks=@()
foreach($kind in @('straight','colored','notification')){
 Initialize-ReferenceExplosions
 foreach($x in @(-16,0,16)){foreach($z in @(-16,0,16)){
  $chunk=$exTerrain.AllocateChunk([int]$x,[int]$z)
  $chunk.AreBehaviorsNotified=$kind-ne'notification'
  $chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')
 }}
 foreach($x in 0..3){$exTerrain.SetCellValueFast($x,64,0,3)}
 $c=New-Circuit;$wire=[int]($ids.WireBlock-bor(16-shl14));$wire2=$wire
 if($kind-eq'colored'){
  $wire=[int]($ids.WireBlock-bor(([int]$wireType.GetMethod('SetColor',$sf).Invoke($null,@([int]16,[int]1)))-shl14))
  $wire2=[int]($ids.WireBlock-bor(([int]$wireType.GetMethod('SetColor',$sf).Invoke($null,@([int]16,[int]2)))-shl14))
 }
 $initial=@([int]($ids.SwitchBlock-bor(8-shl14)),$wire,$wire2,[int]($ids.LightbulbBlock-bor(4-shl14)))
 foreach($x in 0..3){$exTerrain.SetCellValueFast($x,65,0,$initial[$x]);$c.OnElectricElementBlockGenerated($x,65,0)}
 $frames=@()
 foreach($frame in 0..89){
  $action=$null
  if($frame-in@(3,36,50)){
   $switch=$c.GetElectricElement(0,65,0,4);if($null-eq$switch){throw 'Original switch is missing'}
   $hit=New-ObjectOf 'Game.TerrainRaycastResult'
   if(!$switch.OnInteract($hit,$null)){throw 'Original switch interaction failed'}
   $c.OnElectricElementBlockModified(0,65,0);$action='switch'
  }
  if($frame-eq15){$exTerrain.SetCellValueFast(2,65,0,0);$c.OnElectricElementBlockRemoved(2,65,0);$action='cut'}
  if($frame-eq24){$exTerrain.SetCellValueFast(2,65,0,$wire);$c.OnElectricElementBlockAdded(2,65,0);$action='connect'}
  if($frame-eq20-and$kind-eq'notification'){
   foreach($chunk in $exTerrain.AllocatedChunks){$chunk.AreBehaviorsNotified=$true}
   foreach($x in 1..2){$c.OnElectricElementBlockGenerated($x,65,0)};$action='notify_chunks'
  }
  $before=$exTerrain.GetCellValue(3,65,0)
  $c.Update([single](1./30.))
  $values=@(0..3|ForEach-Object{$exTerrain.GetCellValue($_,65,0)})
  # Terrain's event dispatcher is controlled here; its real callback runs unchanged.
  # Run the lamp's actual ChangeCell notification on the next source Update frame.
  if($values[3]-ne$before){$c.OnElectricElementBlockModified(3,65,0)}
  $nodes=@((Read-Field $c 'm_electricElements').Keys)
  $wires=@($nodes|Where-Object{$_.GetType().Name-eq'WireDomainElectricElement'})
  if($frame-eq0-and$kind-ne'notification'-and$wires.Count-lt1){throw 'Original wire domain was not created'}
  $nodeViews=@()
  foreach($node in $nodes){
   $locations=@();foreach($face in $node.CellFaces){$locations+=,@($face.X,$face.Y,$face.Z,$face.Face)}
   $outputs=@(0..5|ForEach-Object{$node.GetOutputVoltage($_)})
   $nodeViews+=,[ordered]@{type=$node.GetType().Name;cells=$locations;outputs=$outputs;connections=$node.Connections.Count}
  }
  $frames+=,[ordered]@{frame=$frame;action=$action;step=$c.CircuitStep;frame_start=$c.FrameStartCircuitStep;remaining=(Read-Field $c 'm_remainingSimulationTime');simulated=[int](Static-Field $et 'SimulatedElectricElements');values=$values;nodes=$nodeViews;wire_domains=$wires.Count}
 }
 $networks+=,[ordered]@{name=$kind;initial=$initial;dt=[single](1./30.);frames=$frames}
}
$doc=[ordered]@{format='ELECTRICITY24/1';assemblies=$hashes;scope='Unmodified original connector/path/packing queries, scheduler clock, button due queue and full source switch-wire-lamp topology/update courses. Controlled loaded terrain, dt, presses and ordinary terrain notifications; production transport and framebuffer are separate.';ids=$ids;enums=$enums;paths=$paths;directions=$directions;faces=$faces;colors=$colors;connectors=$rows;clocks=$clocks;voltage_setters=$setters;buttons=$buttonTraces;networks=$networks}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress))
$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();connector_rows=$rows.Count;connector_queries=$rows.Count*36;clock_frames=720;button_frames=144;voltage_setters=$setters.Count;color_queries=$colors.Count;paths=$paths.Count;network_traces=$networks.Count;network_frames=270}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
