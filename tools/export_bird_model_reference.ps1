[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/bird-model-reference'),[int]$Ticks=180)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
$dm=$game.GetType('Game.DatabaseManager');$profiles=[ordered]@{}
foreach($vd in $dm.GetProperty('EntitiesValuesDictionaries').GetValue($null)) {
 if(!$vd.ContainsKey('BirdModel') -or !$vd['BirdModel']['ModelName']){continue}
 $p=$vd['BirdModel'];$profiles[$vd.DatabaseObject.Name]=[ordered]@{
  model=([string]$p['ModelName'] -replace '^Models/','');fly=[single]$p['FlyAnimationSpeed'];walk=[single]$p['WalkAnimationSpeed'];peck=[single]$p['PeckAnimationSpeed'];bob=[single]$p['WalkBobHeight'];fly_speed=[single]$vd['Locomotion']['FlySpeed'];size=(V $vd['Body']['BoxSize'])
 }
}
$names=@($profiles.Keys)
Initialize-ReferenceShapes -ExtraModels @($profiles.Values.model|Select-Object -Unique) -ExtraOnly
$get=$engine.GetType('Engine.Content.ContentCache').GetMethods()|Where-Object{$_.Name-eq'Get'-and!$_.IsGenericMethod-and$_.GetParameters().Count-eq2}|Select-Object -First 1
$vectorType=$engine.GetType('Engine.Vector3');$dot=$vectorType.GetMethod('Dot',[type[]]@($vectorType,$vectorType))
function Matrix-Array($m){return ,@($m.M11,$m.M12,$m.M13,$m.M14,$m.M21,$m.M22,$m.M23,$m.M24,$m.M31,$m.M32,$m.M33,$m.M34,$m.M41,$m.M42,$m.M43,$m.M44)}
function Bird-State($q){return [ordered]@{phase=$q.MovementAnimationPhase;fly=$q.FlyPhase;peck=(Read-Field $q 'm_peckPhase');bob=$q.Bob;death=$q.DeathPhase;injury=(Read-Field $q 'm_injuryColorFactor');opacity=$q.Opacity}}
$models=[ordered]@{};$traces=@()
foreach($name in $names){
 $vd=$dm.GetMethod('FindEntityValuesDictionary').Invoke($null,@($name,$true));$p=$profiles[$name];$model=$get.Invoke($null,@("Models/$($p.model)",$true))
 $p.wings=($null-ne$model.FindBone('Wing1',$false))-and($null-ne$model.FindBone('Wing2',$false))
 $bones=@();foreach($b in $model.Bones){$bones+=,[ordered]@{name=$b.Name;parent=$(if($b.ParentBone){$b.ParentBone.Index}else{-1});rest=(Matrix-Array $b.Transform)}};$models[$p.model]=$bones
 foreach($scenario in @('walk-stop-reverse','fly-fold','dive-glide','air-water','feed-release','rotation-look','injury-death','clock-variable')){
  Setup-Footsteps 42 $false
  $q=New-ObjectOf 'Game.ComponentBirdModel';Set-Property $q 'Model' $model;Set-Property $footCreature 'ComponentCreatureModel' $q
  $info=New-Blank 'Game.SubsystemGameInfo';$sky=New-Blank 'Game.SubsystemSky';$spawn=New-ObjectOf 'Game.ComponentSpawn'
  Set-Property $footCreature 'ComponentSpawn' $spawn;Set-Property $spawn 'SpawnDuration' ([single]2);Set-Property $spawn 'DespawnDuration' ([single]2);Set-Property $spawn 'SpawnTime' ([double]0)
  Set-Property $body 'BoxSize' $vd['Body']['BoxSize'];Set-Property $footLocomotion 'FlySpeed' $p.fly_speed
  foreach($pair in @(@('m_componentCreature',$footCreature),@('m_componentFrame',$body),@('m_subsystemTime',$clock),@('m_subsystemGameInfo',$info),@('m_subsystemSky',$sky))){Set-Field $q $pair[0] $pair[1]}
  foreach($pair in @(@('m_flyAnimationSpeed','fly'),@('m_walkAnimationSpeed','walk'),@('m_peckAnimationSpeed','peck'),@('m_walkBobHeight','bob'))){Set-Field $q $pair[0] $p[$pair[1]]}
  $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewMatrix' ($engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null))
  $initial=Bird-State $q;$frames=@();$time=[double]0
  for($tick=1;$tick-le$Ticks;$tick++){
   $dt=[single](1./30);$clockDt=$dt;$speed=[single]2;$fly=$null;$standing=$true;$immersion=[single]0;$feed=$false;$health=[single]1;$change=[single]0
   $yaw=[single]0.7;$pitch=[single]0;$roll=[single]0;$look=@([single]1.4,[single]-0.7)
   switch($scenario){
    'walk-stop-reverse' {$steps=@(0,0.1,0.100001,2,0,-2,0);$speed=[single]$steps[[Math]::Min(6,[int][Math]::Floor(($tick-1)/25))]}
    'fly-fold' {$standing=$false;$speed=[single]3;if($tick-le100){$fly=Vec3 0 0.5 0};if($tick-ge30-and$tick-le70){$fly=Vec3 0 1 0}}
    'dive-glide' {$standing=$false;$speed=[single]$(if($tick-le60){4}else{4.0001});$fly=Vec3 0 -0.1 0;if($tick-ge30-and$tick-le130){$fly=Vec3 0 -0.100001 0}}
    'air-water' {$standing=$false;$speed=[single]8;$fly=Vec3 0 0 1;if($tick-ge60-and$tick-le120){$immersion=[single]0.1}}
    'feed-release' {$speed=[single]0;$feed=$tick-le100}
    'rotation-look' {$yaw=[single]($tick*0.021);$pitch=[single](0.9*[Math]::Sin($tick*0.07));$roll=[single](0.6*[Math]::Cos($tick*0.09));$look=@([single](1.6*[Math]::Sin($tick*0.05)),[single](0.8*[Math]::Cos($tick*0.06)));$feed=$tick-ge60-and$tick-le120}
    'injury-death' {if($tick-eq20-or$tick-eq60){$change=[single]-0.1};if($tick-ge90){$health=[single]0};$standing=$false;$fly=Vec3 0 0 1;if($tick-ge130){Set-Property $spawn 'DespawnTime' ([Nullable[double]]4)}}
    'clock-variable' {$dt=[single](@(0,0.001,(1./120),(1./30),0.1,0.3)[$tick%6]);$clockDt=[single]0.025;$fly=Vec3 0 1 0;$standing=$tick%2-eq0;$feed=$tick%7-lt3;$speed=[single]$(if($tick%4-eq0){-3}else{3})}
   }
   $time+=[double]$clockDt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $clockDt;Set-Property $info 'TotalElapsedGameTime' $time
   $body.Position=Vec3 0.5 65 0.5;$body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromYawPitchRoll',[type[]]@([single],[single],[single])).Invoke($null,@($yaw,$pitch,$roll))
   $body.Velocity=$body.Matrix.Forward*$speed
   Set-Property $body 'StandingOnValue' $(if($standing){[Nullable[int]]3}else{$null});Set-Property $body 'ImmersionFactor' $immersion
   Set-Property $footLocomotion 'LastFlyOrder' $fly;Set-Property $footLocomotion 'LookAngles' ([Activator]::CreateInstance($engine.GetType('Engine.Vector2'),$look))
   Set-Property $footHealth 'Health' $health;Set-Property $footHealth 'HealthChange' $change;Set-Property $q 'FeedOrder' $feed
   $q.Update($dt);$q.Animate();$q.CalculateAbsoluteBonesTransforms($camera)
   $state=Bird-State $q;$absolute=@();foreach($bone in $model.Bones){$absolute+=,(Matrix-Array $q.AbsoluteBoneTransformsForCamera[$bone.Index])};$state.absolute=$absolute;$state.eye=(V $q.EyePosition)
   $r=$body.Rotation;$angles=$r.ToYawPitchRoll();$box=$body.BoundingBox
   $frames+=,[ordered]@{tick=$tick;context=[ordered]@{dt=$dt;clock_dt=$clockDt;time=$time;speed=$dot.Invoke($null,@($body.Velocity,$body.Matrix.Forward));velocity=(V $body.Velocity);fly=$(if($null-ne$fly){V $fly}else{$null});standing=$standing;immersion=$immersion;feed=$feed;health=$health;change=$change;despawn=$spawn.DespawnTime;look=$look;angles=(V $angles);rotation=@($r.X,$r.Y,$r.Z,$r.W);height=([single]($box.Max.Y-$box.Min.Y))};state=$state}
  }
  $traces+=,[ordered]@{name="$name-$scenario";template=$name;initial=$initial;frames=$frames};Write-Host "Executed original BirdModel $name $scenario ($Ticks frames)"
 }
}
$result=[ordered]@{format='BIRDMODEL24/1';assemblies=$hashes;profiles=$profiles;models=$models;scope='Actual unmodified original BirdModel.Update/Animate and absolute bones/eyes under declared body, locomotion, health, feeding and spawn contexts; not complete AI, whole-world replay or original GPU parity.';traces=$traces}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40 -Compress))
Write-Host "Exported $($profiles.Count) profiles, $($traces.Count) original bird traces"
