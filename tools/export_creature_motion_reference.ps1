[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/navigation24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
function Motion-State {
 return [ordered]@{position=(V $body.Position);velocity=(V $body.Velocity);rotation=@($body.Rotation.X,$body.Rotation.Y,$body.Rotation.Z,$body.Rotation.W);right=(V $body.Matrix.Right);forward=(V $body.Matrix.Forward);look=@($footLocomotion.LookAngles.X,$footLocomotion.LookAngles.Y);look_order=@($footLocomotion.LookOrder.X,$footLocomotion.LookOrder.Y);last_walk=$(if($null-ne$footLocomotion.LastWalkOrder){@($footLocomotion.LastWalkOrder.X,$footLocomotion.LastWalkOrder.Y)}else{$null});last_turn=@($footLocomotion.LastTurnOrder.X,$footLocomotion.LastTurnOrder.Y);last_jump=$footLocomotion.LastJumpOrder;stun=$footLocomotion.StunTime;slip=$footLocomotion.SlipSpeed;burst=(Read-Field $footLocomotion 'm_swimBurstRemaining');gravity=$body.IsGravityEnabled;ground_drag=$body.IsGroundDragEnabled;water_drag=$body.IsWaterDragEnabled;standing=$body.StandingOnValue;collision=(V $body.CollisionVelocityChange);smooth=$body.IsSmoothRiseEnabled}
}
$traces=@();foreach($case in @(
 @{name='walk-turn';walk=@(0,.3);turn=.7},@{name='walk-zero-turning';walk=@(0,0);turn=1},@{name='walk-backward';walk=@(.25,-.75);turn=-.5},
 @{name='pitch-water';walk=@(0,.6);look=@(.2,.5);immersion=.6},@{name='jump-cow';walk=@(0,.3);jump=1},@{name='jump-horse';template='Horse';walk=@(0,.3);jump=.7},
 @{name='fly-raven';template='Raven';fly=@(.6,.1,0);turn=.5},@{name='swim-fish';template='Bass_Freshwater';swim=@(.1,.2,1);immersion=.8},
 @{name='slip-ice';walk=@(0,1);standing=62},@{name='yaw-wrap';walk=@(0,.3);turn=-1;yaw=3.1},@{name='stun';walk=@(0,.3);turn=.7;stun=.5},@{name='dead';walk=@(0,.3);turn=.7;dead=$true}
)){
 $name=if($case.template){$case.template}else{'Cow'};Setup-Navigation $name
 if($case.yaw){$body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle',[type[]]@($v3,[single])).Invoke($null,@((Vec3 0 1 0),[single]$case.yaw))}
 $initial=Motion-State;Set-Property $footLocomotion 'StunTime' ([single]$case.stun);Set-Property $footHealth 'Health' ([single]$(if($case.dead){0}else{1}))
 $frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le120;$tick++){
  $time += [double]$dt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt
  Set-Property $body 'StandingOnValue' ([Nullable[int]][int]$(if($case.standing){$case.standing}else{3}));Set-Property $body 'ImmersionFactor' ([single]$case.immersion)
  Set-Property $footLocomotion 'LookAngles' $(if($case.look){Vec2 $case.look[0] $case.look[1]}else{Vec2 0 0});$footLocomotion.LookOrder=Vec2 0 0
  $footLocomotion.WalkOrder=$(if($case.walk){Vec2 $case.walk[0] $case.walk[1]}else{$null});$footLocomotion.FlyOrder=$(if($case.fly){Vec3 $case.fly[0] $case.fly[1] $case.fly[2]}else{$null});$footLocomotion.SwimOrder=$(if($case.swim){Vec3 $case.swim[0] $case.swim[1] $case.swim[2]}else{$null});$footLocomotion.TurnOrder=Vec2 ([single]$case.turn) 0;$footLocomotion.JumpOrder=[single]$(if($tick-eq10){$case.jump}else{0})
  $footLocomotion.Update($dt);$frames+=,[ordered]@{tick=$tick;time=$time;state=(Motion-State)}
 }
 $traces+=,[ordered]@{case=(Ordered-NavCase $case);template=$name;initial=$initial;loaded_speeds=@($footLocomotion.WalkSpeed,$footLocomotion.FlySpeed,$footLocomotion.SwimSpeed);frames=$frames};Write-Host "Executed original creature locomotion $($case.name)"
}
$coupled=@();foreach($case in @(@{name='cow-one-metre';template='Cow';height=1},@{name='horse-one-metre';template='Horse';height=1},@{name='cow-two-metres';template='Cow';height=2},@{name='cow-no-jump';template='Cow';height=1;no_jump=$true},@{name='cow-turn-to-target';template='Cow';height=0;dest=@(7,65,-8)})){
 Setup-Navigation $case.template;$initial=Motion-State;$cells=@()
 if($case.height){for($x=-4;$x-le4;$x++){for($y=65;$y-lt65+$case.height;$y++){$value=if($case.no_jump){86}else{3};$exTerrain.SetCellValueFast($x,$y,-2,$value);$cells+=,@($x,$y,-2,$value)}}}
 $dest=if($case.dest){$case.dest}else{@(.5,65,-8)};Nav-Destination $dest ([single]0.3) ([single]1) $true
 $frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le300;$tick++){
  $time += [double]$dt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt;Nav-ClearOrders
  $et=$engine.GetType('Engine.Time');$et.GetField('<FrameStartTime>k__BackingField',$sf).SetValue($null,$time);$et.GetField('<FrameDuration>k__BackingField',$sf).SetValue($null,$dt);$et.GetField('<PreviousFrameStartTime>k__BackingField',$sf).SetValue($null,($time-[double]$dt));$et.GetField('<FrameIndex>k__BackingField',$sf).SetValue($null,[int]$tick)
  $navPilot.Update($dt);$navJump.Update($dt);$orders=Nav-Orders;$footLocomotion.Update($dt);$body.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;orders=$orders;pilot=(Nav-PilotState);autojump=(Read-Field $navJump 'm_lastAutoJumpTime');state=(Motion-State)}
 }
 $coupled+=,[ordered]@{case=(Ordered-NavCase $case);dest=$dest;cells=$cells;initial=$initial;loaded_speeds=@($footLocomotion.WalkSpeed,$footLocomotion.FlySpeed,$footLocomotion.SwimSpeed);frames=$frames};Write-Host "Executed original Pilot/AutoJump/Locomotion/Body $($case.name)"
}
$doc=[ordered]@{format='CREATURE-MOTION24/1';assemblies=$hashes;scope='Actual unmodified Locomotion.Load/Update (no player/mount/VR), plus explicit-order Pilot/AutoJump/Locomotion/Body coupled land traces. Actual frame rotation normalization, fractional jumps, body collisions and terrain boxes. Original Engine.Time.FrameStartTime/FrameDuration are declared equal to simulation time/dt for the documented server sleep-periodic clock adaptation. No high-level behavioral AI or original device playback claim.';traces=$traces;coupled=$coupled}
$file=Join-Path $OutputDirectory 'motion.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'motion-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;motion_frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;coupled=$coupled.Count;coupled_frames=($coupled|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
