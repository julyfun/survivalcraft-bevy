[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/metabolism24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_metabolism_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'export_ladders_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$dt=[single](1./30.);$traces=[Collections.Generic.List[object]]::new()
$cases=@(@{name='walk-flat';ticks=31;walk=$true},@{name='shoes-walk';ticks=90;walk=$true;shoes=$true},@{name='fatigue-jump';ticks=450;tap=$true},@{name='fatigue-shoes';ticks=450;tap=$true;shoes=$true},@{name='recover';ticks=900;tap=$true;recover=$true},@{name='water-idle';ticks=600;water=$true},@{name='water-low';ticks=600;water=$true;stamina=.05},@{name='water-taps';ticks=600;water=$true;tap=$true},@{name='crouch-walk';ticks=120;walk=$true;crouch=$true})
foreach($case in $cases){
 Setup-LadderMotion
 $motionBody=$body;$motionLoco=$footLocomotion;$motionCreature=$footCreature;$motionTerrain=$exTerrain;$motionSub=$exSub;$motionClock=$clock
 Setup-Metabolism
 $script:body=$motionBody;$script:exTerrain=$motionTerrain;$script:exSub=$motionSub;$script:clock=$motionClock;$script:clothingClock=$motionClock;$script:clothingBody=$motionBody;$script:clothingLocomotion=$motionLoco
 Set-Property $clothingPlayer 'ComponentBody' $body;Set-Property $clothingPlayer 'ComponentLocomotion' $motionLoco
 Set-Field $clothing 'm_componentBody' $body;Set-Field $vitals 'm_subsystemTime' $clock;Set-Field $metaGuiAudio 'm_subsystemTime' $clock
 Set-Field $metaModel 'm_componentCreature' $motionCreature;Set-Field $motionLoco 'm_componentLevel' $metaLevel;Set-Field $motionLoco 'm_subsystemGameInfo' $clothingInfo
 $clothingPlayer.PlayerData.Level=[single]1
 foreach($chunk in $exTerrain.AllocatedChunks){$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid');for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){$chunk.SetCellValueFast($x,64,$z,3)}}}
 if($case.water){for($x=0;$x-le12;$x++){for($z=0;$z-le12;$z++){foreach($y in 65..68){$exTerrain.SetCellValueFast($x,$y,$z,18)}}}}
 $start=if($case.water){@(4.5,66,4.5)}else{@(.5,65,.5)};$body.Position=Vec3 $start[0] $start[1] $start[2];Set-Property $body 'StandingOnValue' $(if($case.water){$null}else{[Nullable[int]]3})
 foreach($key in @('Mass','Density','MaxSmoothRiseHeight')){Set-Property $body $key ([single]$profile.body[$key])}
 $size=$profile.body.BoxSize.Split(',');$air=$profile.body.AirDrag.Split(',');$waterDrag=$profile.body.WaterDrag.Split(',')
 Set-Property $body 'BoxSize' (Vec3 $size[0] $size[1] $size[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $waterDrag[0] $waterDrag[1]);Set-Property $body 'CanCrouch' $true;$body.IsSmoothRiseEnabled=$true
 Set-Field $body 'm_subsystemTerrain' $exSub;Set-Field $body 'm_subsystemTime' $clock;Set-Field $body 'm_subsystemBodies' (New-ObjectOf 'Game.SubsystemBodies');Set-Field $body 'm_subsystemAudio' $exAudio
 $moving=New-Blank 'Game.SubsystemMovingBlocks';Set-Field $moving 'm_movingBlockSets' ([Activator]::CreateInstance($moving.GetType().GetField('m_movingBlockSets',$flags).FieldType));Set-Field $body 'm_subsystemMovingBlocks' $moving
 $fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $exSub;Set-Property $fluid 'SubsystemTime' $clock;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$field=$entity.GetType().GetField('m_components',$flags);$field.SetValue($entity,[Activator]::CreateInstance($field.FieldType));Set-Field $body 'm_entity' $entity
 if($case.shoes){$clothing.SetClothes([Enum]::ToObject($slotType,3),[int[]]@(203-bor(29-shl14)))}
 $stamina=[single]$(if($case.ContainsKey('stamina')){$case.stamina}else{1});Set-Property $vitals 'Stamina' $stamina;Set-Field $vitals 'm_lastStamina' $stamina
 $initialDensity=$body.Density;$frames=[Collections.Generic.List[object]]::new();$elapsed=[double]0
 for($tick=1;$tick-le$case.ticks;$tick++){
  $elapsed+=[double]$dt;$vitalEngineTime.GetProperty('FrameStartTime',$sf).SetValue($null,$elapsed);$vitalEngineTime.GetProperty('FrameDuration',$sf).SetValue($null,$dt)
  $rawWalk=if($case.walk-and$tick-gt1){[single[]]@(1,0)}else{[single[]]@(0,0)};$jump=[bool]($case.tap-and$tick%3-eq0-and(!$case.recover-or$tick-le300))
  if($case.crouch-and$tick-eq30){$body.TargetCrouchFactor=[single]1}
  $walking=if($body.CrouchFactor-gt0){[single[]]@([single]($rawWalk[0]*[single]0.66),[single]($rawWalk[1]*[single]0.66))}else{$rawWalk}
  $motionLoco.WalkOrder=Vec2 $walking[0] $walking[1];$motionLoco.JumpOrder=[single][int]$jump
  Set-Field $metaModel 'm_eyePosition' $null;$eye=$metaModel.EyePosition.Y-$body.Position.Y
  $r=Meta-Frame $elapsed $dt ([single[]]@(0,0)) 0 $body.ImmersionDepth $body.ImmersionFactor ([bool]($null-ne$body.StandingOnValue)) $false $false -DynamicBody
  # Nullable StandingOnValue is boxed as int/null in PowerShell; this call's
  # standing argument is unused for DynamicBody and never changes the body.
  Set-Property $metaLevel 'SpeedFactor' ([single]$r.factors[1]);$jumpOrder=$motionLoco.JumpOrder
  $motionLoco.Update($dt);$driven=V $body.Velocity;Set-Field $body 'm_fluidEffectsPlayed' $true;$body.Update($dt)
  $frames.Add([ordered]@{tick=$tick;time=$elapsed;walk=$rawWalk;requested_jump=$jump;jump_order=$jumpOrder;toggle_crouch=[bool]($case.crouch-and$tick-eq30);eye_height=$eye;factors=$r.factors;vitals=$r.state;clock=$r.clock;driven=$driven;position=(V $body.Position);velocity=(V $body.Velocity);density=$body.Density;immersion=$body.ImmersionFactor;depth=$body.ImmersionDepth;standing=$body.StandingOnValue;crouch=$body.CrouchFactor})
 }
 $traces.Add([ordered]@{name=$case.name;dt=$dt;start=$start;water=[bool]$case.water;initial_stamina=$stamina;initial_density=$initialDensity;layers=(Clothing-Snapshot).layers;frames=$frames});Write-Host "Executed original food/stamina/locomotion/body $($case.name)"
}
$rules=@();foreach($id in @(0,3,18)){$rules+=,[ordered]@{id=$id;collidable=$blocks[$id].IsCollidable;friction=$blocks[$id].FrictionFactor;no_smooth_rise=$blocks[$id].NoSmoothRise}}
$doc=[ordered]@{format='METABOLISM-BODY24/1';assemblies=$hashes;profile=$profile;blocks=$rules;chunks=@($exTerrain.AllocatedChunks|ForEach-Object{,@($_.Coords.X,$_.Coords.Y)});scope='Actual level factor calls, UpdateFood/UpdateStamina, Locomotion.Update, Body.Update in explicit phase order. Shared real body/last orders; actual HumanModel eye calculation with Bob=0. Source clock windows recorded; no method patched. Creature locomotion excludes player statistics/hints. No full player controller, sleep/disease progression, Eat or full Health.Update.';traces=$traces}
$file=Join-Path $OutputDirectory 'body.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'body-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{cases=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()}) -Depth 8))
