[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/quadruped24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraModels @('Cow','Horse','Giraffe') -ExtraOnly
$dm=$game.GetType('Game.DatabaseManager');$all=$dm.GetProperty('EntitiesValuesDictionaries').GetValue($null)
$profiles=[ordered]@{}
foreach($vd in $all){if(!$vd.ContainsKey('FourLeggedModel')){continue};$q=$vd['FourLeggedModel'];$custom=[ordered]@{};foreach($e in $vd['CreatureSounds']['CustomFootstepSounds']){$custom[$e.Key]=[string]$e.Value}
 $profiles[$vd.DatabaseObject.Name]=[ordered]@{height=[single]$vd['Body']['BoxSize'].Y;model=([string]$q['ModelName']-replace '^Models/','');walk=[single]$q['WalkAnimationSpeed'];front=[single]$q['WalkFrontLegsAngle'];hind=[single]$q['WalkHindLegsAngle'];canter_angle=[single]$q['CanterLegsAngleFactor'];bob=[single]$q['WalkBobHeight'];feed_leg=[bool]$q['MoveLegWhenFeeding'];can_canter=[bool]$q['CanCanter'];can_trot=[bool]$q['CanTrot'];canter_sound=[bool]$q['UseCanterSound'];custom=$custom}
}
$get=$engine.GetType('Engine.Content.ContentCache').GetMethods()|Where-Object{$_.Name-eq'Get'-and!$_.IsGenericMethod-and$_.GetParameters().Count-eq2}|Select-Object -First 1
function Matrix-Array($m){return ,@($m.M11,$m.M12,$m.M13,$m.M14,$m.M21,$m.M22,$m.M23,$m.M24,$m.M31,$m.M32,$m.M33,$m.M34,$m.M41,$m.M42,$m.M43,$m.M44)}
$available=@($profiles.Values.model|Select-Object -Unique|Where-Object{Test-Path (Join-Path $root "assets/imported/Models/$_.bin")})
Initialize-ReferenceShapes -ExtraModels $available -ExtraOnly
foreach($p in $profiles.Values){$p.neck=$null;if($available-contains$p.model){$m=$get.Invoke($null,@("Models/$($p.model)",$true));$p.neck=($null-ne$m.FindBone('Neck',$false))}}
$traces=@();$models=[ordered]@{}
foreach($name in @('Cow','Horse','Giraffe')){
 $vd=$dm.GetMethod('FindEntityValuesDictionary').Invoke($null,@($name,$true));$p=$profiles[$name];$model=$get.Invoke($null,@("Models/$($p.model)",$true))
 $bones=@();foreach($b in $model.Bones){$bones+=,[ordered]@{name=$b.Name;parent=$(if($b.ParentBone){$b.ParentBone.Index}else{-1});rest=(Matrix-Array $b.Transform)}};$models[$p.model]=$bones
 foreach($scenario in @('thresholds','reverse-slip','air-water','feed-attack','injury-death')){
  Setup-Footsteps 42 $false
  $q=New-ObjectOf 'Game.ComponentFourLeggedModel';Set-Property $q 'Model' $model
  Set-Property $footCreature 'ComponentCreatureModel' $q
  $info=New-Blank 'Game.SubsystemGameInfo';$sky=New-Blank 'Game.SubsystemSky';$spawn=New-ObjectOf 'Game.ComponentSpawn'
  Set-Property $footCreature 'ComponentSpawn' $spawn;Set-Property $spawn 'SpawnDuration' ([single]2);Set-Property $spawn 'DespawnDuration' ([single]2);Set-Property $spawn 'SpawnTime' ([double]0)
  Set-Property $body 'BoxSize' $vd['Body']['BoxSize'];Set-Property $footLocomotion 'WalkSpeed' ([single]$vd['Locomotion']['WalkSpeed'])
  foreach($pair in @(@('m_componentCreature',$footCreature),@('m_componentFrame',$body),@('m_subsystemTime',$clock),@('m_subsystemGameInfo',$info),@('m_subsystemSky',$sky),@('m_subsystemSoundMaterials',$materialAudio),@('m_subsystemAudio',$exAudio))){Set-Field $q $pair[0] $pair[1]}
  foreach($pair in @(@('m_walkAnimationSpeed','walk'),@('m_walkFrontLegsAngle','front'),@('m_walkHindLegsAngle','hind'),@('m_canterLegsAngleFactor','canter_angle'),@('m_walkBobHeight','bob'),@('m_moveLegWhenFeeding','feed_leg'),@('m_canCanter','can_canter'),@('m_canTrot','can_trot'),@('m_useCanterSound','canter_sound'))){Set-Field $q $pair[0] $p[$pair[1]]}
  $soundValues=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$soundValues.Add('CustomFootstepSounds',$vd['CreatureSounds']['CustomFootstepSounds']);Set-Field $footSounds 'm_valuesDictionary' $soundValues
  Set-Field $q 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@(42)))
  $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewMatrix' ($engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null))
  $initial=[ordered]@{phase=$q.MovementAnimationPhase;footsteps=(Read-Field $q 'm_footstepsPhase');bob=$q.Bob;feed=(Read-Field $q 'm_feedFactor');butt=(Read-Field $q 'm_buttFactor');butt_phase=(Read-Field $q 'm_buttPhase');death=$q.DeathPhase;injury=(Read-Field $q 'm_injuryColorFactor');legs=@((Read-Field $q 'm_legAngle1'),(Read-Field $q 'm_legAngle2'),(Read-Field $q 'm_legAngle3'),(Read-Field $q 'm_legAngle4'));head=(Read-Field $q 'm_headAngleY')}
  $frames=@();$time=[double]0
  for($tick=1;$tick-le180;$tick++){
   $dt=[single](1./30.);$time += [double]$dt;$speed=[single]2;$standing=$true;$immersion=[single]0;$slip=$null;$feed=$false;$attack=$false;$health=[single]1;$change=[single]0
   switch($scenario){
    'thresholds' {$steps=@(0,.2,.200001,([single]$footLocomotion.WalkSpeed*.5),([single]$footLocomotion.WalkSpeed*.5+.00001),([single]$footLocomotion.WalkSpeed*.7),([single]$footLocomotion.WalkSpeed*.7+.00001),0,4);$speed=[single]$steps[[int][Math]::Floor(($tick-1)/20)]}
    'reverse-slip' {$speed=[single]-2;if($tick-gt60){$slip=[single]5};if($tick-gt120){$slip=[single]0}}
    'air-water' {$speed=[single]8;$standing=$false;if($tick-gt60-and$tick-le120){$immersion=[single]0.1}}
    'feed-attack' {$feed=$tick-le90;$attack=$tick-ge45-and$tick-le120;$speed=[single]0}
    'injury-death' {if($tick-eq20-or$tick-eq40){$change=[single]-.1};if($tick-ge90){$health=[single]0};if($tick-ge120){Set-Property $spawn 'DespawnTime' ([Nullable[double]]4)}}
   }
   Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt;Set-Property $info 'TotalElapsedGameTime' $time
   $body.Position=Vec3 .5 65 .5;$body.Velocity=Vec3 0 0 (-$speed);Set-Property $body 'StandingOnValue' $(if($standing){[Nullable[int]]3}else{$null});Set-Property $body 'ImmersionFactor' $immersion
   Set-Property $footLocomotion 'SlipSpeed' $slip;Set-Property $footLocomotion 'LookAngles' ([Activator]::CreateInstance($engine.GetType('Engine.Vector2'),@([single]1.4,[single]-.7)))
   Set-Property $footHealth 'Health' $health;Set-Property $footHealth 'HealthChange' $change;Set-Property $q 'FeedOrder' $feed;Set-Property $q 'AttackOrder' $attack
   (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
   $q.Update($dt);$q.Animate();$q.CalculateAbsoluteBonesTransforms($camera)
   $absolute=@();foreach($bone in $model.Bones){$absolute+=,(Matrix-Array $q.AbsoluteBoneTransformsForCamera[$bone.Index])}
   $state=[ordered]@{phase=$q.MovementAnimationPhase;footsteps=(Read-Field $q 'm_footstepsPhase');gait=[int](Read-Field $q 'm_gait');bob=$q.Bob;feed=(Read-Field $q 'm_feedFactor');butt=(Read-Field $q 'm_buttFactor');butt_phase=(Read-Field $q 'm_buttPhase');hit=$q.IsAttackHitMoment;death=$q.DeathPhase;injury=(Read-Field $q 'm_injuryColorFactor');legs=@((Read-Field $q 'm_legAngle1'),(Read-Field $q 'm_legAngle2'),(Read-Field $q 'm_legAngle3'),(Read-Field $q 'm_legAngle4'));head=(Read-Field $q 'm_headAngleY');opacity=$q.Opacity;diffuse=(V $q.DiffuseColor);mode=[int]$q.RenderingMode;random=(Read-Field $q 'm_random').State;pitch=(Read-Field $materialAudio 'm_random').State;clips=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds);absolute=$absolute}
   $frames+=,[ordered]@{tick=$tick;context=[ordered]@{dt=$dt;time=$time;speed=$speed;walk_speed=$footLocomotion.WalkSpeed;slip=$slip;standing=$standing;immersion=$immersion;feed=$feed;attack=$attack;health=$health;change=$change;despawn=$spawn.DespawnTime;look=@(1.4,-.7)};state=$state}
  }
  $traces+=,[ordered]@{name="$name-$scenario";template=$name;initial=$initial;frames=$frames};Write-Host "Executed original four-legged Update/Animate $name-$scenario"
 }
}
$canter=@($listContent.Invoke($null,@('Audio/Footsteps/CanterDirt'))|ForEach-Object{$_.Name})
$directories=[ordered]@{};foreach($p in $profiles.Values){foreach($dir in $p.custom.Values){if($dir-and!$directories.Contains($dir)){$directories[$dir]=@($listContent.Invoke($null,@([string]$dir))|ForEach-Object{$_.Name})}}}
$props=[ordered]@{format='QUADRUPED-PROFILES24/1';profiles=$profiles;canter=$canter;directories=$directories}
$data=Join-Path $root 'src/data/quadruped24.json';$text=ConvertTo-Json -InputObject $props -Depth 15 -Compress;if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$text){[IO.File]::WriteAllText($data,$text)}
$doc=[ordered]@{format='QUADRUPED24/1';assemblies=$hashes;scope='Actual unmodified FourLeggedModel.Update, CreatureModel.Update, Animate/AnimateCreature and absolute bone hierarchy; explicit body, look, feed/attack, health and spawn contexts. No AI, attack damage, random-look, original GPU or device playback claim.';models=$models;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($bytes);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))

$m=$engine.GetType('Engine.MathUtils').GetMethod('DegToRad',[type[]]@([single]));$mathCases=@()
foreach($v in @(0,3,8,25,40,50,55,65,-65,0.1,89.9,180)){$r=$m.Invoke($null,@([single]$v));$mathCases+=,[ordered]@{degrees=[single]$v;radians=$r;bits=[BitConverter]::SingleToInt32Bits($r)}}
$math=[ordered]@{source='Actual unmodified Engine.MathUtils.DegToRad reflection invocation and original IL';engine_sha256=(Get-FileHash $engine.Location).Hash.ToLowerInvariant();method_il=[Convert]::ToHexString($m.GetMethodBody().GetILAsByteArray());operation_order='degrees / 180f * PI';cases=$mathCases}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'math.json'),(ConvertTo-Json -InputObject $math -Depth 8))
