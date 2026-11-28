[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/navigation24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
Add-Type -TypeDefinition @'
using System;using System.Collections.Generic;
public static class OriginalNavigationProperties {
 public static int[] Runs(Func<int,bool> getter,int id) {
  var values=new bool[262144];for(int i=0;i<values.Length;i++)values[i]=getter(id|(i<<14));
  int period=values.Length;for(int n=1;n<=values.Length;n*=2){bool same=true;for(int i=n;i<values.Length;i++)if(values[i]!=values[i%n]){same=false;break;}if(same){period=n;break;}}
  var runs=new List<int>();runs.Add(period);for(int i=0;i<period;i++)if(i==0||values[i]!=values[i-1]){runs.Add(i);runs.Add(values[i]?1:0);}return runs.ToArray();
 }
}
'@
$props=@();foreach($id in 0..1023){$b=$blocks[$id];if($b.BlockIndex-ne$id){continue};$call=$b.GetType().GetMethod('ShouldAvoid').CreateDelegate([Func[int,bool]],$b);$props+=,[ordered]@{id=$id;collidable=$b.IsCollidable;no_jump=$b.NoAutoJump;friction=$b.FrictionFactor;no_smooth=$b.NoSmoothRise;avoid=([OriginalNavigationProperties]::Runs($call,$id))}}
$profiles=[ordered]@{};foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){if(!$v.ContainsKey('Locomotion')){continue};$l=$v['Locomotion'];$p=[ordered]@{};foreach($key in @('WalkSpeed','SwimSpeed','FlySpeed','TurnSpeed','LookSpeed','InAirWalkFactor','WalkSpeedWhenTurning')){$p[$key]=[single]$l[$key]};foreach($key in @('LookAutoLevelX','LookAutoLevelY')){$p[$key]=[bool]$l[$key]};if($v.ContainsKey('AutoJump')){$p.AutoJump=$v['AutoJump']['AlwaysEnabled'];$p.JumpStrength=[single]$v['AutoJump']['JumpStrength']};$profiles[$v.DatabaseObject.Name]=$p}
$data=Join-Path $root 'src/data/navigation24.json';$json=ConvertTo-Json -InputObject ([ordered]@{format='NAVIGATION-PROPERTIES24/1';blocks=$props;profiles=$profiles}) -Depth 12 -Compress;if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$json){[IO.File]::WriteAllText($data,$json)}
$traces=@()
foreach($case in @(
 @{name='walk-stuck';dest=@(.5,65,-8);ticks=240},@{name='arrive';dest=@(.5,65,-.3);ticks=12},@{name='ray-blocked';dest=@(.5,65,-.3);range=3;ray=$true;wall=$true;ticks=12},
 @{name='above-below';dest=@(.5,67,.5);ticks=180},@{name='turn-right';dest=@(8,65,.5);ticks=120},@{name='negative-speed';dest=@(.5,65,-8);speed=-.2;ticks=90},
 @{name='set-retarget';dest=@(.5,65,-8);retarget=$true;ticks=150},@{name='water-swim';template='Bass_Freshwater';dest=@(5,67,-8);water=$true;ticks=90},@{name='raven-fly';template='Raven';dest=@(4,73,-8);ticks=90},@{name='raven-land';template='Raven';dest=$null;air=$true;ticks=60},
 @{name='avoid-body';dest=@(.5,65,-8);neighbor=@(.8,65,-1.5);ticks=90},@{name='body-on-line';dest=@(.5,65,-8);neighbor=@(.5,65,-1.5);ticks=90},@{name='dont-avoid-body';dest=@(.5,65,-8);neighbor=@(.8,65,-1.5);dont=$true;ticks=90},@{name='body-height';dest=@(.5,65,-8);neighbor=@(.8,66.10001,-1.5);ticks=90}
)){
 $name=if($case.template){$case.template}else{'Cow'};Setup-Navigation $name
 $neighbor=$null;if($case.neighbor){$neighbor=New-ObjectOf 'Game.ComponentBody';$neighbor.Position=Vec3 $case.neighbor[0] $case.neighbor[1] $case.neighbor[2];Set-Property $neighbor 'BoxSize' (Vec3 .5 1.7 .5);$navBodies.GetType().GetMethod('AddBody',$flags).Invoke($navBodies,@($neighbor))|Out-Null;$navAllBodies+=,$neighbor}
 if($case.wall){$exTerrain.SetCellValueFast(0,65,0,3)}
 $speed=[single]$(if($case.ContainsKey('speed')){$case.speed}else{.3});$range=[single]$(if($case.range){$case.range}else{1})
 Nav-Destination $case.dest $speed $range $false ([bool]$case.ray) $false $(if($case.dont){$neighbor}else{$null})
 $frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le$case.ticks;$tick++){
  $time += [double]$dt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt
  $body.Position=Vec3 .5 65 .5;Set-Property $body 'ImmersionFactor' ([single]$(if($case.water){.8}else{0}));Set-Property $body 'StandingOnValue' $(if($case.air){$null}else{[Nullable[int]]3})
  Set-Property $body 'CollisionVelocityChange' (Vec3 0 0 $(if($tick-gt60){1}else{0}))
  $action=$null;if($case.retarget-and$tick-eq70){$action=@(.6,65,-9);Nav-Destination $action};if($case.retarget-and$tick-eq110){$action=@(-9,65,.5);Nav-Destination $action}
  Nav-ClearOrders;$navPilot.Update($dt)
  $frames+=,[ordered]@{time=$time;dt=$dt;position=(V $body.Position);forward=(V $body.Matrix.Forward);standing=$body.StandingOnValue;immersion=$body.ImmersionFactor;collision=(V $body.CollisionVelocityChange);retarget=$action;orders=(Nav-Orders);state=(Nav-PilotState)}
 }
 $traces+=,[ordered]@{case=(Ordered-NavCase $case);profile=$name;loaded_speeds=@($footLocomotion.WalkSpeed,$footLocomotion.FlySpeed,$footLocomotion.SwimSpeed);frames=$frames};Write-Host "Executed original Pilot $($case.name)"
}
$safe=@();foreach($value in @(0,3,18,92,104,127,86,226,(226-bor(1-shl14)),(209-bor(1-shl14)),209)){foreach($depth in @(0,1,2,4,5,6,7,8)){foreach($risk in @($false,$true)){
 Setup-Navigation;for($x=-3;$x-le3;$x++){for($z=-3;$z-le3;$z++){for($y=56;$y-le66;$y++){$exTerrain.SetCellValueFast($x,$y,$z,0)};$exTerrain.SetCellValueFast($x,65-$depth,$z,$value)}}
 Set-Property $navPilot 'TakeRisks' $risk;$position=Vec3 .5 65 .5;$direction=Vec3 0 0 -5
 $result=$navPilot.GetType().GetMethod('IsTerrainSafeToGo',$flags).Invoke($navPilot,@($position,$direction))
 $safe+=,[ordered]@{value=$value;depth=$depth;risk=$risk;position=(V $position);direction=(V $direction);safe=$result}
}}}
$doc=[ordered]@{format='NAVIGATION24/1';assemblies=$hashes;scope='Actual unmodified Pilot.Load/SetDestination/Update/terrain safety/nearest-body avoidance and real SubsystemBodies registration; explicit stationary body/terrain/retarget inputs. Does not execute full behavioral AI, locomotion or physics in these traces.';traces=$traces;safety=$safe}
$file=Join-Path $OutputDirectory 'pilot.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'pilot-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();registered_blocks=$props.Count;avoid_calls=262144*$props.Count;profiles=$profiles.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;safety=$safe.Count}) -Depth 8))
