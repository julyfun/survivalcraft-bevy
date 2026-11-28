[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/pathfinding24'),[switch]$SetupOnly)
$ErrorActionPreference='Stop'
$pathSetupOnly=$SetupOnly
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_behavior.ps1')
. (Join-Path $PSScriptRoot 'reference_pathfinding.ps1')
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
$pathDoors=@($blocks|Select-Object -Unique|Where-Object{$game.GetType('Game.DoorBlock').IsInstanceOfType($_)-or$game.GetType('Game.TrapdoorBlock').IsInstanceOfType($_)-or$game.GetType('Game.FenceGateBlock').IsInstanceOfType($_)})
$pathModels=@($pathDoors|ForEach-Object{(Read-Field $_ 'm_modelName').Substring(7)}|Select-Object -Unique)
Initialize-ReferenceShapes -ExtraModels $pathModels
foreach($b in $pathDoors){$b.Initialize()}
$properties=@();foreach($i in 0..1023){$b=$blocks[$i];$zero=($game.GetType('Game.DoorBlock').IsInstanceOfType($b)-or$game.GetType('Game.FenceGateBlock').IsInstanceOfType($b));$ignore=($game.GetType('Game.DoorBlock').IsInstanceOfType($b)-or$game.GetType('Game.TrapdoorBlock').IsInstanceOfType($b));$boxes=@();if($zero-or$ignore){foreach($dataValue in 0..15){$variant=@();foreach($box in $b.GetCustomCollisionBoxes($exSub,($i-bor($dataValue-shl14)))){$variant+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)};$boxes+=,$variant}};$properties+=,[ordered]@{id=$i;walk_zero=$zero;ignore_door=$ignore;wrap=$game.GetType('Game.FenceGateBlock').IsInstanceOfType($b);boxes=$boxes}}
$json=ConvertTo-Json -InputObject $properties -Depth 8 -Compress;$data=Join-Path $root 'src/data/pathfinding24.json';if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$json){[IO.File]::WriteAllText($data,$json)}
if($pathSetupOnly){return}
$routes=@()
foreach($kind in @('flat','wall','step','cactus','gap','slab','door','door-open','trapdoor','fence-gate')){foreach($size in @(@(.5,1.77,.5),@(1.3,1.4,1.3))){foreach($budget in @(0,1,10,500)){
 Setup-Pathfinding;$cells=@()
 $value=switch($kind){'cactus'{127};'slab'{53};'door'{56};'door-open'{56-bor(4-shl14)};'trapdoor'{83};'fence-gate'{166};default{3}}
 if($kind-ne'flat'){
  for($z=-3;$z-le3;$z++){foreach($y in $(if($kind-eq'gap'){@(64)}elseif($kind-in@('wall','cactus','door','door-open')){@(65,66)}else{@(65)})){
   $cell=@(3,$y,$z,$(if($kind-eq'gap'){0}else{$value}));$cells+=,$cell;$exTerrain.SetCellValueFast($cell[0],$cell[1],$cell[2],$cell[3])
  }}
 }
 $case=[ordered]@{name=$kind;start=@(.5,65.01,.5);end=@(8.5,65.01,.5);size=$size;range=1;budget=$budget;ignore=$false}
 $request=Original-PathRequest $case
 Set-Field $pathWorld 'Request' $request;$result=Read-Field $request 'PathfindingResult';$pathAstar.Path=$result.Path
 $pathAstar.FindPath((Read-Field $request 'Start'),(Read-Field $request 'End'),[single]1,[int]$budget)
 $raw=[ordered]@{cost=$pathAstar.PathCost;checked=$pathAstar.ClosedStorage.Dictionary.Count;path=@($result.Path|ForEach-Object{,@($_.X,$_.Y,$_.Z)})}
 $pathSubsystem.GetType().GetMethod('ProcessRequest',$flags).Invoke($pathSubsystem,@($request))|Out-Null
 $routes+=,[ordered]@{case=$case;cells=$cells;raw=$raw;result=(Path-Result $result)}
}}
 Write-Host "Executed actual original terrain A-star/smoothing $kind"
}
$doc=[ordered]@{format='PATHFINDING24/1';assemblies=$hashes;scope='Actual unchanged AStar<Vector3>.FindPath, terrain World neighbor/cost/heuristic/goal, ProcessRequest and SmoothPath. Declared nine allocated flat-floor chunks and fixed body boxes. ProcessRequest is invoked synchronously without launching the original wall-clock worker; production completion timing must be an explicit server adaptation.';routes=$routes}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();routes=$routes.Count}) -Depth 8))
