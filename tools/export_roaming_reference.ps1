[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/roaming-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1');Initialize-ReferenceShapes
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_behavior.ps1')
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location,$entities.Location) -TypeDefinition ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'reference_roaming.cs')))
$profiles=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if($v.ContainsKey('Locomotion')){$profiles[$v.DatabaseObject.Name]=[ordered]@{walk=$v.ContainsKey('WalkAroundBehavior');look=$v.ContainsKey('LookAroundBehavior');fly=$v.ContainsKey('FlyAroundBehavior');swim=$v.ContainsKey('SwimAroundBehavior');water_turn=[single]$v['Body']['WaterTurnSpeed'];water_sway=[single]$v['Body']['WaterSwayAngle']}}
}
function Setup-Roaming([string]$kind,[string]$scene,[int]$seed,[bool]$withLook=$false){
 Setup-Behavior $(if($kind-eq'fly'){'Seagull'}else{'Shark_Bull'}) $seed
 $script:roam=New-ObjectOf $(if($kind-eq'fly'){'Game.ComponentFlyAroundBehavior'}else{'Game.ComponentSwimAroundBehavior'})
 $script:roamTerrain=[RoamProbe]::World($scene);Set-Property $exSub 'Terrain' $roamTerrain;$script:exTerrain=$roamTerrain
 Set-Field $roam 'm_entity' $entity;Set-Field $roam 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed)))
 (Read-Field $entity 'm_components').Add($roam)
 Nav-Load $roam ([Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary')))
 $selected=Read-Field $behaviorSelector 'm_behaviors';$selected.Clear();if($withLook){$selected.Add($behaviorLook)};$selected.Add($roam)
 $body.Position=Vec3 0.5 65 0.5
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$cache.Invoke($null,@('Textures/WaterSplashParticle',[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))))|Out-Null
 Set-Field $body 'm_subsystemParticles' (New-ObjectOf 'Game.SubsystemParticles')
 $swimFluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $swimFluid 'SubsystemTerrain' $exSub;Set-Property $swimFluid 'SubsystemTime' $clock;Set-Field $body 'm_subsystemFluidBlockBehavior' $swimFluid
 Set-Property $body 'WaterTurnSpeed' ([single]$navValues['Body']['WaterTurnSpeed']);Set-Property $body 'WaterSwayAngle' ([single]$navValues['Body']['WaterSwayAngle'])
}
function Roam-State {
 return [ordered]@{state=(Read-Field $roam 'm_stateMachine').CurrentState;active=$roam.IsActive;importance=$roam.ImportanceLevel;random=(Read-Field $roam 'm_random').State;angle=$(if($roam.GetType().Name-eq'ComponentFlyAroundBehavior'){Read-Field $roam 'm_angle'}else{[single]0})}
}
function Path-Row {return [ordered]@{point=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;stuck=$behaviorPath.IsStuck;changed=(Read-Field $behaviorPath 'm_destinationChanged');next=(Read-Field $behaviorPath 'm_nextUpdateTime')}}
$destinations=@()
foreach($kind in @('fly','swim')){$scenes=if($kind-eq'fly'){@('fly-flat','fly-heights','fly-ridge')}else{@('pool','shallow','empty','magma-wall','slab-wall')};foreach($scene in $scenes){foreach($seed in @(0,1,42,9217)){
 Setup-Roaming $kind $scene $seed
 $method=$roam.GetType().GetMethod($(if($kind-eq'fly'){'EstimateHeight'}else{'FindDestination'}),$flags)
 $before=(Read-Field $roam 'm_random').State
 $value=if($kind-eq'fly'){$method.Invoke($roam,@((Vec2 -0.001 0.5),[int]8))}else{$method.Invoke($roam,@())}
 $destinations+=,[ordered]@{kind=$kind;scene=$scene;seed=$seed;position=(V $body.Position);size=(V $body.BoxSize);sample=@(-0.001,0.5);before=$before;after=(Read-Field $roam 'm_random').State;value=$(if($null-eq$value){$null}elseif($kind-eq'fly'){[single]$value}else{V $value})};$roamTerrain.Dispose()
}}}
$rays=@();Setup-Roaming 'swim' 'pool' 42
foreach($end in @(@(.5,90,.5),@(.5,40,.5),@(40,65,.5),@(-40,65,.5),@(.5,65,40),@(.5,65,-40),@(.5,65,.5))){$start=Vec3 .5 65.5 .5;$distance=[RoamProbe]::WaterExit($exSub,$start,(Vec3 $end[0] $end[1] $end[2]));$rays+=,[ordered]@{scene='pool';start=(V $start);end=$end;distance=$distance}}
$roamTerrain.Dispose()
$traces=@();foreach($kind in @('fly','swim')){foreach($seed in @(0,42)){
 $scene=if($kind-eq'fly'){'fly-heights'}else{'pool'};Setup-Roaming $kind $scene $seed
 $frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le240;$tick++){
  $time+=[double]$dt;Behavior-FrameClock $time $dt $tick
  $active=!(($tick-ge100-and$tick-lt120)-or$tick-ge220);$roam.IsActive=$active
  if($tick%17-eq0){Set-Property $behaviorPath 'Destination' $null}
  Set-Property $behaviorPath 'IsStuck' ([bool]($tick%29-eq0))
  $roam.Update($dt)
  $frames+=,[ordered]@{tick=$tick;active=$active;forced_no_goal=($tick%17-eq0);forced_stuck=($tick%29-eq0);state=(Roam-State);path=(Path-Row)}
 }
 $traces+=,[ordered]@{kind=$kind;scene=$scene;seed=$seed;dt=$dt;position=(V $body.Position);size=(V $body.BoxSize);frames=$frames};$roamTerrain.Dispose()
}}
$coupled=@();foreach($kind in @('fly','swim')){
 $scene=if($kind-eq'fly'){'fly-flat'}else{'pool'};Setup-Roaming $kind $scene 42 ($kind-eq'fly')
 $frames=@();$time=[double]0;$dt=[single](1./30.);$initial=[ordered]@{position=(V $body.Position);size=(V $body.BoxSize);velocity=(V $body.Velocity);rotation=@($body.Rotation.X,$body.Rotation.Y,$body.Rotation.Z,$body.Rotation.W);standing=$body.StandingOnValue;immersion=$body.ImmersionFactor;water_turn=$body.WaterTurnSpeed;water_sway=$body.WaterSwayAngle}
 for($tick=1;$tick-le900;$tick++){
  $time+=[double]$dt;Behavior-FrameClock $time $dt $tick;Nav-ClearOrders
  $behaviorSelector.Update($dt);if($kind-eq'fly'){$behaviorLook.Update($dt)};$roam.Update($dt);$behaviorPath.Update($dt);$navPilot.Update($dt)
  # Deterministic declared wall-clock/hash phase, matching the authority's stable entity phase 17.
  $engine.GetType('Engine.Time').GetProperty('FrameStartTime',$sf).SetValue($null,($time+(17.-($body.GetHashCode()%1000))/6.))
  $orders=Nav-Orders;$footLocomotion.Update($dt);$body.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;roam=(Roam-State);path=(Path-Row);orders=$orders;pilot=(Nav-PilotState);look_active=$behaviorLook.IsActive;look_importance=$behaviorLook.ImportanceLevel;position=(V $body.Position);velocity=(V $body.Velocity);rotation=@($body.Rotation.X,$body.Rotation.Y,$body.Rotation.Z,$body.Rotation.W);immersion=$body.ImmersionFactor;standing=$body.StandingOnValue}
 }
 $coupled+=,[ordered]@{kind=$kind;scene=$scene;seed=42;initial=$initial;loaded_speeds=@($footLocomotion.WalkSpeed,$footLocomotion.FlySpeed,$footLocomotion.SwimSpeed);frames=$frames};$roamTerrain.Dispose()
}
$doc=[ordered]@{format='ROAMING24/1';assemblies=$hashes;scope='Unmodified original FlyAround/SwimAround Load, EstimateHeight/FindDestination/Update with declared original terrain, body bounds, active/path input traces. Coupled traces additionally run original selector, LookAround when present, Pathfinding, Pilot, Locomotion and Body in declared stable Default order; original XML water turning/sway fields and CPU-only splash creation with unused texture placeholder; deterministic wall-clock/hash phase17. No model Animate/Draw/GPU claim. Original real air/non-water raycasts and random draw order retained.';height_cache=[RoamProbe]::HeightCache();profiles=$profiles;destinations=$destinations;rays=$rays;traces=$traces;coupled=$coupled}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 32 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;destinations=$destinations.Count;rays=$rays.Count;traces=$traces.Count;frames=960;coupled_traces=$coupled.Count;coupled_frames=1800};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
