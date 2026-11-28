[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/navigation24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
$cases=@(
 @{name='right';walk=@(1,0);collision=@(-1,0);axis=@(1,0)},@{name='left';walk=@(-1,0);collision=@(1,0);axis=@(-1,0)},@{name='forward';walk=@(0,1);collision=@(0,1);axis=@(0,-1)},@{name='backward';walk=@(0,-1);collision=@(0,-1);axis=@(0,1)},
 @{name='exact-dot';walk=@(.6,.8);collision=@(-1,0);axis=@(1,0)},@{name='over-dot';walk=@(.600001,.799999);collision=@(-1,0);axis=@(1,0)},
 @{name='body-contact';walk=@(1,0);collision=@(-1,0);axis=@(1,0);body=$true},@{name='crouching';walk=@(1,0);collision=@(-1,0);axis=@(1,0);crouch=.001},
 @{name='no-walk';collision=@(-1,0);axis=@(1,0)},@{name='no-impact';walk=@(1,0);collision=@(0,0);axis=@(1,0)},@{name='wrong-impact';walk=@(1,0);collision=@(1,0);axis=@(1,0)},
 @{name='disabled';walk=@(1,0);collision=@(-1,0);axis=@(1,0);disabled=$true},@{name='low-ceiling';walk=@(1,0);collision=@(-1,0);axis=@(1,0);ceiling=$true},
 @{name='side-obstacle';walk=@(1,0);collision=@(-1,0);axis=@(1,0);side=$true},@{name='no-auto-jump';walk=@(1,0);collision=@(-1,0);axis=@(1,0);no_jump=$true},
 @{name='existing-jump';walk=@(1,0);collision=@(-1,0);axis=@(1,0);jump=1},@{name='horse-strength';template='Horse';walk=@(1,0);collision=@(-1,0);axis=@(1,0)},
 @{name='negative-coordinate';position=@(-.0001,65,-.0001);walk=@(1,0);collision=@(-1,0);axis=@(1,0)}
)
$traces=@();foreach($case in $cases){
 $template=if($case.template){$case.template}else{'Cow'};Setup-Navigation $template
 $game.GetType('Game.SettingsManager').GetProperty('AutoJump',$sf).SetValue($null,(!$case.disabled));if($case.disabled){Set-Field $navJump 'm_alwaysEnabled' $false}
 $pos=if($case.position){$case.position}else{@(.5,65,.5)};$body.Position=Vec3 $pos[0] $pos[1] $pos[2]
 if($case.crouch){Set-Property $body 'CanCrouch' $true};Set-Property $body 'CrouchFactor' ([single]$case.crouch)
 $point=$body.Position+(Vec3 $case.axis[0] 0 $case.axis[1]);$x=[int][Math]::Floor($point.X);$y=[int][Math]::Floor($point.Y);$z=[int][Math]::Floor($point.Z)
 $cells=@();if(!$case.side){$cells+=,@($x,$y,$z,$(if($case.no_jump){86}else{3}))}else{$cells+=,@($x,$y,($z-1),3)};if($case.ceiling){$cells+=,@($x,($y+1),$z,3)}
 foreach($c in $cells){$exTerrain.SetCellValueFast($c[0],$c[1],$c[2],$c[3])}
 Set-Property $footLocomotion 'LastWalkOrder' $(if($case.walk){Vec2 $case.walk[0] $case.walk[1]}else{$null});Set-Property $body 'CollisionVelocityChange' (Vec3 $case.collision[0] 0 $case.collision[1])
 $frames=@();$times=@(0,[double][single]0.3,.30000002);foreach($i in 10..60){$times+=,[double]([single]($i/30.))}
 foreach($time in $times){Set-Field $clock 'm_gameTime' $time;$footLocomotion.JumpOrder=[single]$case.jump;Set-Field $navJump 'm_collidedWithBody' ([bool]$case.body);$navJump.Update([single](1./30.));$frames+=,[ordered]@{time=$time;jump=$footLocomotion.JumpOrder;last=(Read-Field $navJump 'm_lastAutoJumpTime');collided=(Read-Field $navJump 'm_collidedWithBody')}}
 $traces+=,[ordered]@{case=(Ordered-NavCase $case);template=$template;position=$pos;cells=$cells;strength=$navValues['AutoJump']['JumpStrength'];frames=$frames}
}
$doc=[ordered]@{format='AUTOJUMP24/1';assemblies=$hashes;scope='Actual unmodified AutoJump.Load/Update. Explicit previous-body collision/last-walk/crouch/contact and settings; source setters and block properties. No input movement or Body.Update in these parameter traces.';traces=$traces}
$file=Join-Path $OutputDirectory 'autojump.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));[IO.File]::WriteAllText((Join-Path $OutputDirectory 'autojump-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
