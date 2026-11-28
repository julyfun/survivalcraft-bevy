[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/pathfinding24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_pathfinding_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$stateTraces=@()
foreach($case in @(
 @{name='direct-stuck';budget=0;random=$false},@{name='random-escape';budget=0;random=$true},
 @{name='wall-path';budget=500;random=$true;wall=$true},@{name='no-route-random';budget=500;random=$true;closed=$true},
 @{name='no-route-stuck';budget=500;random=$false;closed=$true},@{name='queue-full';budget=500;random=$true;full=$true}
)){
 Setup-Pathfinding;$cells=@()
 if($case.wall){for($z=-3;$z-le3;$z++){foreach($y in 65..66){$cells+=,@(3,$y,$z,3);$exTerrain.SetCellValueFast(3,$y,$z,3)}}}
 if($case.closed){for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){if($x-ne0-or$z-ne0){foreach($y in 65..67){$cells+=,@($x,$y,$z,3);$exTerrain.SetCellValueFast($x,$y,$z,3)}}}}}
 $requests=Read-Field $pathSubsystem 'm_requests'
 if($case.full){for($i=0;$i-lt10;$i++){$r=New-ObjectOf 'Game.PathfindingResult';$pathSubsystem.QueuePathSearch((Vec3 .5 65.01 .5),(Vec3 8.5 65.01 .5),[single]1,$body.BoxSize,$false,500,$r)}}
 $time=[double]0;$nextWorker=[double]0;$dt=[single](1./30.);$frames=@()
 for($tick=1;$tick-le360;$tick++){
  $time += [double]$dt;Behavior-FrameClock $time $dt $tick
  $set=$tick-in@(1,160);if($set){$behaviorPath.SetDestination((Vec3 $(if($tick-eq1){8.5}else{12.5}) 65.01 .5),[single]1,[single]1.5,[int]$case.budget,[bool]$case.random,$false,$true,$null)}
  $forceStuck=$tick-eq25-or($case.random-and$case.budget-eq0-and$tick-in@(80,120,150));if($forceStuck){Set-Property $navPilot 'IsStuck' $true}
  $pilotStop=$tick-in@(70,100,130,190);if($pilotStop){$navPilot.Stop()}
  $stop=$tick-eq220;if($stop){$behaviorPath.Stop()}
  $worker=$false
  if(!$case.full-and$time-ge$nextWorker-and$requests.Count-gt0){$request=$requests.Dequeue();$pathSubsystem.GetType().GetMethod('ProcessRequest',$flags).Invoke($pathSubsystem,@($request))|Out-Null;$nextWorker=$time+.25;$worker=$true}
  $behaviorPath.Update($dt);$r=Read-Field $behaviorPath 'm_pathfindingResult'
  $frames+=,[ordered]@{tick=$tick;time=$time;set=$set;force_stuck=$forceStuck;pilot_stop=$pilotStop;stop=$stop;worker=$worker;state=[ordered]@{phase=(Read-Field $behaviorPath 'm_stateMachine').CurrentState;destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;max_positions=$behaviorPath.MaxPathfindingPositions;random_movements=$behaviorPath.UseRandomMovements;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;stuck=$behaviorPath.IsStuck;changed=(Read-Field $behaviorPath 'm_destinationChanged');next=(Read-Field $behaviorPath 'm_nextUpdateTime');congestion=(Read-Field $behaviorPath 'm_pathfindingCongestion');last_destination=$(if($null-ne(Read-Field $behaviorPath 'm_lastPathfindingDestination')){V (Read-Field $behaviorPath 'm_lastPathfindingDestination')}else{$null});last_search=(Read-Field $behaviorPath 'm_lastPathfindingTime');moves=(Read-Field $behaviorPath 'm_randomMoveCount');random=(Read-Field $behaviorPath 'm_random').State;result=(Path-Result $r);pilot_destination=$(if($null-ne$navPilot.Destination){V $navPilot.Destination}else{$null});pilot_speed=$navPilot.Speed;pilot_range=$navPilot.Range;pilot_ignore=$navPilot.IgnoreHeightDifference;pilot_ray=$navPilot.RaycastDestination;pilot_risk=$navPilot.TakeRisks;pilot_stuck=$navPilot.IsStuck;queued=$requests.Count}}
 }
 $stateTraces+=,[ordered]@{case=(Ordered-NavCase $case);cells=$cells;position=(V $body.Position);size=(V $body.BoxSize);walk=$footLocomotion.WalkSpeed;frames=$frames};Write-Host "Executed original Pathfinding states $($case.name)"
}
$doc=[ordered]@{format='PATH-STATES24/1';assemblies=$hashes;scope='Actual original Pathfinding/Pilot destination methods, QueuePathSearch capacity and A-star ProcessRequest. Declared stationary body and Pilot stuck/arrival inputs; worker driven before component update at deterministic simulation time, with 250ms spacing. This scheduling is the server adapter, not a claim about source wall-clock completion timing.';traces=$stateTraces}
$file=Join-Path $OutputDirectory 'states.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 35 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'states-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$stateTraces.Count;frames=($stateTraces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
