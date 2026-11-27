[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/level24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_level_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'export_ladders_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$dt=[single](1./30.);$cases=[Collections.Generic.List[object]]::new()
$presets=@(
 @{name='bare';level=1;stamina=1;values=@();female=$false;diseases=0},
 @{name='starter';level=1;stamina=1;values=@(32,37,1,0,26,29);female=$false;diseases=0},
 @{name='fur';level=1;stamina=1;values=@(18,6,7,26,8);female=$false;diseases=0},
 @{name='level21';level=21;stamina=1;values=@();female=$false;diseases=0},
 @{name='level21-starter';level=21;stamina=1;values=@(32,37,1,0,26,29);female=$false;diseases=0},
 @{name='female-tired';level=10;stamina=.1;values=@(29);female=$true;diseases=0},
 @{name='sick-flu';level=21;stamina=.25;values=@(29);female=$false;diseases=5},
 @{name='coughing';level=1;stamina=1;values=@(29);female=$false;diseases=8}
)
$metadata=$game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null)
foreach($preset in $presets){foreach($scene in @('one-metre','flat-jump','backward','water-look','ladder-jump')){
 Setup-LadderMotion;Setup-Level
 $values=@($preset.values|ForEach-Object{203-bor($_-shl14)})
 foreach($slot in 0..3){$vs=[int[]]@($values|Where-Object{[int]$metadata[(($_-shr14)-band255)].Slot-eq$slot});$clothingType.GetMethod('SetClothes').Invoke($clothing,@([Enum]::ToObject($slotType,$slot),$vs))|Out-Null}
 Set-LevelContext $preset.female $preset.level $preset.stamina 2 $preset.diseases
 $factors=Level-Factors;Set-Property $level 'SpeedFactor' ([single]$factors[2]);Set-Field $footLocomotion 'm_componentLevel' $level
 foreach($chunk in $exTerrain.AllocatedChunks){$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid');for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){$chunk.SetCellValueFast($x,64,$z,3)}}}
 if($scene-eq'one-metre'){for($x=2;$x-le12;$x++){for($z=0;$z-le2;$z++){$exTerrain.SetCellValueFast($x,65,$z,3)}}}
 if($scene-eq'water-look'){for($x=0;$x-le12;$x++){for($z=0;$z-le12;$z++){foreach($y in 65..68){$exTerrain.SetCellValueFast($x,$y,$z,18)}}}}
 if($scene-eq'ladder-jump'){foreach($y in 65..72){$exTerrain.SetCellValueFast(0,$y,0,59);$exTerrain.SetCellValueFast(0,$y,-1,3)}}
 $start=if($scene-eq'backward'){@(.5,65,8.5)}elseif($scene-eq'water-look'){@(4.5,66,8.5)}elseif($scene-eq'ladder-jump'){@(.5,66,.5)}else{@(.5,65,.5)}
 $body.Position=Vec3 $start[0] $start[1] $start[2];Set-Property $body 'StandingOnValue' $(if($scene-in@('water-look','ladder-jump')){$null}else{[Nullable[int]]3})
 foreach($key in @('Mass','Density','MaxSmoothRiseHeight')){Set-Property $body $key ([single]$profile.body[$key])}
 $size=$profile.body.BoxSize.Split(',');$air=$profile.body.AirDrag.Split(',');$waterDrag=$profile.body.WaterDrag.Split(',')
 Set-Property $body 'BoxSize' (Vec3 $size[0] $size[1] $size[2]);Set-Property $body 'AirDrag' (Vec2 $air[0] $air[1]);Set-Property $body 'WaterDrag' (Vec2 $waterDrag[0] $waterDrag[1]);Set-Property $body 'CanCrouch' $true;$body.IsSmoothRiseEnabled=$true
 Set-Field $body 'm_subsystemTerrain' $exSub;Set-Field $body 'm_subsystemTime' $clock;Set-Field $body 'm_subsystemBodies' (New-ObjectOf 'Game.SubsystemBodies')
 $moving=New-Blank 'Game.SubsystemMovingBlocks';Set-Field $moving 'm_movingBlockSets' ([Activator]::CreateInstance($moving.GetType().GetField('m_movingBlockSets',$flags).FieldType));Set-Field $body 'm_subsystemMovingBlocks' $moving
 $fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $exSub;Set-Property $fluid 'SubsystemTime' $clock;Set-Field $body 'm_subsystemFluidBlockBehavior' $fluid
 Set-Field $body 'm_subsystemAudio' $exAudio
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$field=$entity.GetType().GetField('m_components',$flags);$field.SetValue($entity,[Activator]::CreateInstance($field.FieldType));Set-Field $body 'm_entity' $entity
 $pitch=[single]$(if($scene-eq'water-look'){.7}else{0})
 $frames=[Collections.Generic.List[object]]::new();$elapsed=[double]0
 for($tick=1;$tick-le90;$tick++){
  $elapsed+=[double]$dt;Set-Field $clock 'm_gameTime' $elapsed;Set-Field $clock 'm_gameTimeDelta' $dt
  $engine.GetType('Engine.Time').GetProperty('FrameStartTime',$sf).SetValue($null,$elapsed);$engine.GetType('Engine.Time').GetProperty('FrameDuration',$sf).SetValue($null,$dt)
  $walk=if($scene-eq'flat-jump'){@(0,0)}elseif($scene-eq'backward'){@(0,-1)}elseif($scene-in@('water-look','ladder-jump')){@(0,1)}else{@(1,0)}
  $jump=($scene-in@('one-metre','flat-jump')-and$tick-eq10)-or($scene-eq'ladder-jump'-and$tick-eq20)-or($scene-eq'water-look'-and$tick-eq30)
  $footLocomotion.WalkOrder=Vec2 $walk[0] $walk[1];$footLocomotion.JumpOrder=[single][int]$jump
  Set-Property $footLocomotion 'LookAngles' (Vec2 0 $pitch);$footLocomotion.LookOrder=Vec2 0 0
  Set-Field $body 'm_fluidEffectsPlayed' $true
  try{$footLocomotion.Update($dt);$driven=V $body.Velocity;$body.Update($dt)}catch{throw "$($preset.name) $scene tick $tick : $($_.Exception.ToString())"}
  $frames.Add([ordered]@{tick=$tick;time=$elapsed;walk=$walk;jump=$jump;driven=$driven;position=(V $body.Position);velocity=(V $body.Velocity);standing=$body.StandingOnValue;ladder=$footLocomotion.LadderValue;immersion=$body.ImmersionFactor})
 }
 $cases.Add([ordered]@{name="$($preset.name)-$scene";scene=$scene;female=$preset.female;level=[single]$preset.level;stamina=[single]$preset.stamina;diseases=$preset.diseases;layers=(Clothing-Snapshot).layers;factors=$factors;start=$start;pitch=$pitch;dt=$dt;frames=$frames})
 Write-Host "Executed original $($preset.name) $scene"
}}
$rules=@();foreach($id in @(0,3,18,59)){$rules+=,[ordered]@{id=$id;collidable=$blocks[$id].IsCollidable;friction=$blocks[$id].FrictionFactor;no_smooth_rise=$blocks[$id].NoSmoothRise}}
$chunks=@($exTerrain.AllocatedChunks|ForEach-Object{,@($_.Coords.X,$_.Coords.Y)})
$doc=[ordered]@{format='LEVEL-MOVEMENT24/1';assemblies=$hashes;profile=$profile;blocks=$rules;chunks=$chunks;scope='Actual ComponentLevel.Calculate*Factor outputs feed original locomotion SpeedFactor, then unmodified Locomotion.Update and Body.Update at 30 Hz. Fixed level/vital/disease context; excludes full Level.Update/VitalStats/disease progression, player GUI warnings and dynamic neighbors. Original initial clothing density is not applied to controlled body density. Full level cases include ordinary jump, backward walk, pitched water and ladder jump. No original methods patched.';cases=$cases}
$file=Join-Path $OutputDirectory 'movement.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 26 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'movement-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=$cases.Count*90}) -Depth 6))
