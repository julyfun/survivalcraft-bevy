[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/ladders24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_ladders_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$traces=@();$dt=[single](1./30.)
foreach($case in @(@{name='wood-up';id=59},@{name='iron-up';id=213},@{name='wood-down';id=59;down=$true},@{name='wood-jump-away';id=59;jump=$true},@{name='wood-remove-midair';id=59;remove=$true},@{name='wood-creative-release';id=59;fly=$true})){
 Setup-LadderMotion
 foreach($chunk in $exTerrain.AllocatedChunks){$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid');for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){$chunk.SetCellValueFast($x,64,$z,3)}}}
 for($y=65;$y-le69;$y++){$exTerrain.SetCellValueFast(0,$y,0,[int]$case.id);$exTerrain.SetCellValueFast(0,$y,-1,3)}
 for($z=-3;$z-le-1;$z++){$exTerrain.SetCellValueFast(0,69,$z,3)}
 $body.Position=Vec3 .5 65 1.1;Set-Property $body 'StandingOnValue' ([Nullable[int]]3)
 foreach($key in @('Mass','Density','MaxSmoothRiseHeight')){Set-Property $body $key ([single]$profile.body[$key])}
 $size=$profile.body.BoxSize.Split(',');$air=$profile.body.AirDrag.Split(',');$waterDrag=$profile.body.WaterDrag.Split(',')
 Set-Property $body 'BoxSize' (Vec3 $size[0] $size[1] $size[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $waterDrag[0] $waterDrag[1]);Set-Property $body 'CanCrouch' $true;$body.IsSmoothRiseEnabled=$true
 Set-Field $body 'm_subsystemTerrain' $exSub;Set-Field $body 'm_subsystemTime' $clock
 Set-Field $body 'm_subsystemBodies' (New-ObjectOf 'Game.SubsystemBodies');$moving=New-Blank 'Game.SubsystemMovingBlocks';Set-Field $moving 'm_movingBlockSets' ([Activator]::CreateInstance($moving.GetType().GetField('m_movingBlockSets',$flags).FieldType));Set-Field $body 'm_subsystemMovingBlocks' $moving
 $fluid=New-Blank 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $exSub;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid
 $frames=@();$elapsed=[double]0
 for($tick=1;$tick-le240;$tick++){
  $elapsed+=[double]$dt;Set-Field $clock 'm_gameTime' $elapsed;Set-Field $clock 'm_gameTimeDelta' $dt
  $timeType=$engine.GetType('Engine.Time');$timeType.GetProperty('FrameStartTime',$sf).SetValue($null,$elapsed);$timeType.GetProperty('FrameDuration',$sf).SetValue($null,$dt)
  $walk=if($case.down-and$tick-ge38-and$tick-le75){[single](-1)}elseif($tick-le160){[single]1}else{[single]0}
  $jump=[bool]($case.jump-and$tick-eq40);$yaw=if($case.jump-and$tick-ge40){[single][Math]::PI}else{[single]0}
  if($case.ContainsKey('remove')-and$tick-eq40){for($y=65;$y-le69;$y++){$exTerrain.SetCellValueFast(0,$y,0,0)}}
  $body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),$yaw))
  $footLocomotion.WalkOrder=Vec2 0 $walk;$footLocomotion.JumpOrder=[single][int]$jump;$footLocomotion.IsCreativeFlyEnabled=[bool]($case.fly-and$tick-ge40)
  (Read-Field $exAudio 'm_queuedSounds').Clear();$footLocomotion.Update($dt);$driven=V $body.Velocity;$body.Update($dt);$footModel.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$elapsed;walk=$walk;jump=$jump;yaw=$yaw;flying=$footLocomotion.IsCreativeFlyEnabled;remove_ladders=[bool]($case.ContainsKey('remove')-and$tick-eq40);driven_velocity=$driven;position=(V $body.Position);velocity=(V $body.Velocity);standing=$body.StandingOnValue;collision=(V $body.CollisionVelocityChange);stopped=(Read-Field $body 'm_stoppedTime');ladder=$footLocomotion.LadderValue;activation=(Read-Field $footLocomotion 'm_ladderActivationTime');phase=(Read-Field $footModel 'm_footstepsPhase');gravity=$body.IsGravityEnabled;sounds=(Queued-Sounds)}
 }
 $traces+=,[ordered]@{name=$case.name;id=$case.id;dt=$dt;frames=$frames};Write-Host "Executed original full ladder/body/model $($case.name)"
}
$rules=@();foreach($id in @(0,3,59,213)){$rules+=,[ordered]@{id=$id;collidable=$blocks[$id].IsCollidable;friction=$blocks[$id].FrictionFactor;no_smooth_rise=$blocks[$id].NoSmoothRise}}
$doc=[ordered]@{format='LADDER-BODY24/1';assemblies=$hashes;profile=$profile;blocks=$rules;scope='Actual unmodified ComponentLocomotion.Update, ComponentBody.Update and ComponentHumanModel.Update in original phase order. Original initialized ladder meshes/collision, flat wall course, no dynamic neighbors/water/player stats; exact game/frame clock. Normal source walk/jump/flight orders, no method patching.';traces=$traces}
$file=Join-Path $OutputDirectory 'body.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='LADDER-BODY24/1';traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'body-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
