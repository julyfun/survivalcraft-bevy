[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/fish-model-reference-v1'),[int]$Ticks=120)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
$dm=$game.GetType('Game.DatabaseManager');$all=$dm.GetProperty('EntitiesValuesDictionaries').GetValue($null)
$profiles=[ordered]@{}
foreach($vd in $all){
 if(!$vd.ContainsKey('FishModel') -or !$vd['FishModel']['ModelName']){continue}
 $p=$vd['FishModel'];$profiles[$vd.DatabaseObject.Name]=[ordered]@{model=([string]$p['ModelName'] -replace '^Models/','');vertical=[bool]$p['HasVerticalTail'];swim_speed=[single]$p['SwimAnimationSpeed'];turn_speed=[single]$vd['Locomotion']['TurnSpeed'];size=(V $vd['Body']['BoxSize'])}
}
$names=@('Bass_Freshwater','Shark_Tiger','Ray_Yellow','Orca')
Initialize-ReferenceShapes -ExtraModels @($names|ForEach-Object{$profiles[$_].model}|Select-Object -Unique) -ExtraOnly
$get=$engine.GetType('Engine.Content.ContentCache').GetMethods()|Where-Object{$_.Name-eq'Get'-and!$_.IsGenericMethod-and$_.GetParameters().Count-eq2}|Select-Object -First 1
function Matrix-Array($m){return ,@($m.M11,$m.M12,$m.M13,$m.M14,$m.M21,$m.M22,$m.M23,$m.M24,$m.M31,$m.M32,$m.M33,$m.M34,$m.M41,$m.M42,$m.M43,$m.M44)}
function Fish-State($q){
 $tail=Read-Field $q 'm_tailTurn'
 $tails=@();foreach($field in @('m_tail1Bone','m_tail2Bone')){
  $m=$q.GetBoneTransform((Read-Field $q $field).Index)
  $tails+=,@($(if($null-ne$m){[single][Math]::Atan2(-$m.M32,$m.M33)}else{0}),$(if($null-ne$m){[single][Math]::Atan2(-$m.M21,$m.M11)}else{0}))
 }
 $jaw=Read-Field $q 'm_jawBone';$m=$(if($jaw){$q.GetBoneTransform($jaw.Index)}else{$null})
 $pose=[ordered]@{offset=0;roll=0;tails=$tails;jaw=$(if($null-ne$m){[single][Math]::Atan2(-$m.M32,$m.M33)}else{0})}
 return [ordered]@{phase=$q.MovementAnimationPhase;bite=(Read-Field $q 'm_bitingPhase');wag=(Read-Field $q 'm_tailWagPhase');turn=@($tail.X,$tail.Y);depth=(Read-Field $q 'm_digInDepth');dig_phase=(Read-Field $q 'm_digInTailPhase');hit=$q.IsAttackHitMoment;death=$q.DeathPhase;injury=(Read-Field $q 'm_injuryColorFactor');opacity=$q.Opacity;pose=$pose}
}
$models=[ordered]@{};$traces=@()
foreach($name in $names){
 $vd=$dm.GetMethod('FindEntityValuesDictionary').Invoke($null,@($name,$true));$p=$profiles[$name];$model=$get.Invoke($null,@("Models/$($p.model)",$true))
 $bones=@();foreach($b in $model.Bones){$bones+=,[ordered]@{name=$b.Name;parent=$(if($b.ParentBone){$b.ParentBone.Index}else{-1});rest=(Matrix-Array $b.Transform)}};$models[$p.model]=$bones
 foreach($scenario in @('swim','turn-bend','dig','attack-release','feed-attack','ice-death','wrap-variable','body-rotation')){
  Setup-Footsteps 42 $false
  $q=New-ObjectOf 'Game.ComponentFishModel';Set-Property $q 'Model' $model;Set-Property $footCreature 'ComponentCreatureModel' $q
  $info=New-Blank 'Game.SubsystemGameInfo';$sky=New-Blank 'Game.SubsystemSky';$spawn=New-ObjectOf 'Game.ComponentSpawn'
  Set-Property $footCreature 'ComponentSpawn' $spawn;Set-Property $spawn 'SpawnDuration' ([single]2);Set-Property $spawn 'DespawnDuration' ([single]2);Set-Property $spawn 'SpawnTime' ([double]0)
  Set-Property $body 'BoxSize' $vd['Body']['BoxSize'];Set-Property $footLocomotion 'TurnSpeed' $p.turn_speed
  foreach($pair in @(@('m_componentCreature',$footCreature),@('m_componentFrame',$body),@('m_subsystemTime',$clock),@('m_subsystemGameInfo',$info),@('m_subsystemSky',$sky))){Set-Field $q $pair[0] $pair[1]}
  Set-Field $q 'm_swimAnimationSpeed' $p.swim_speed;Set-Field $q 'm_hasVerticalTail' $p.vertical
  if($scenario-eq'wrap-variable'){Set-Property $q 'MovementAnimationPhase' ([single]999.99);Set-Field $q 'm_bitingPhase' ([single]0.49);Set-Field $q 'm_tailWagPhase' ([single]0.99)}
  $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewMatrix' ($engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null))
  $initial=Fish-State $q;$frames=@();$time=[double]0
  for($tick=1;$tick-le$Ticks;$tick++){
   $dt=[single](1./30);$swim=$null;$turn=[single]0;$bend=$null;$dig=[single]0;$attack=$false;$feed=$false;$health=[single]1;$change=[single]0;$ice=$false;$yaw=[single]0.7;$pitch=[single]0;$roll=[single]0
   switch($scenario){
    'swim' {if($tick-gt20){$swim=Vec3 .5 0 0};if($tick-gt40){$swim=Vec3 .9949874 0 0};if($tick-gt60){$swim=Vec3 .9949875 0 0};if($tick-gt80){$swim=Vec3 1 0 0};if($tick-gt100){$swim=Vec3 0 0 0}}
    'turn-bend' {$turn=[single][Math]::Sin($tick*.07);if($tick-ge20-and$tick-le60){$bend=[single]-.8}}
    'dig' {$dig=[single]$(if($tick-le60){.6}else{0});$turn=[single]0.5}
    'attack-release' {$attack=($tick-ge10-and$tick-le70)-or$tick-ge100}
    'feed-attack' {$feed=$tick-le40-or$tick-ge80;$attack=$tick-ge20-and$tick-le90}
    'ice-death' {$swim=Vec3 1 0 0;$attack=$tick-le100;$ice=$tick-ge30-and$tick-le60;if($tick-eq20-or$tick-eq40){$change=[single]-.1};if($tick-ge90){$health=[single]0};if($tick-ge105){Set-Property $spawn 'DespawnTime' ([Nullable[double]]3.5)}}
    'wrap-variable' {$dt=[single](@(0,.001,(1./120),(1./60),(1./30),.1,.3)[$tick%7]);$swim=Vec3 1 0 0;$attack=($tick%3)-ne0;$feed=($tick%5)-eq0;$dig=[single](($tick%4)*.1);$turn=[single]-.6}
    'body-rotation' {$swim=Vec3 0 1 0;$yaw=[single]($tick*.023);$pitch=[single](.7*[Math]::Sin($tick*.07));$roll=[single](.5*[Math]::Cos($tick*.09));$attack=$tick-ge30;if($tick-ge90){$health=[single]0}}
   }
   $time+=[double]$dt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt;Set-Property $info 'TotalElapsedGameTime' $time
   if($null-eq$turn-or$null-eq$yaw){throw 'A declared scalar context became null'}
   $body.Position=Vec3 .5 65 .5;$body.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromYawPitchRoll',[type[]]@([single],[single],[single])).Invoke($null,@($yaw,$pitch,$roll))
   # Original read-only getter is m_embeddedInIceCounter >= 2. Declare that
   # previous-Body context while executing the model's own methods unchanged.
   Set-Field $body 'm_embeddedInIceCounter' ([int]$(if($ice){2}else{0}));Set-Property $body 'ImmersionFactor' ([single]1)
   Set-Property $footLocomotion 'LastSwimOrder' $swim;Set-Property $footLocomotion 'LastTurnOrder' ([Activator]::CreateInstance($engine.GetType('Engine.Vector2'),@($turn,[single]0)))
   Set-Property $footHealth 'Health' $health;Set-Property $footHealth 'HealthChange' $change
   Set-Property $q 'AttackOrder' $attack;Set-Property $q 'FeedOrder' $feed;Set-Property $q 'BendOrder' $bend;Set-Property $q 'DigInOrder' $dig
   $q.Update($dt);$q.Animate();$q.CalculateAbsoluteBonesTransforms($camera)
   $state=Fish-State $q;$absolute=@();foreach($bone in $model.Bones){$absolute+=,(Matrix-Array $q.AbsoluteBoneTransformsForCamera[$bone.Index])};$state.absolute=$absolute;$state.eye=(V $q.EyePosition)
   $r=$body.Rotation;$angles=$r.ToYawPitchRoll();$box=$body.BoundingBox
   $frames+=,[ordered]@{tick=$tick;context=[ordered]@{dt=$dt;time=$time;swim=$(if($null-ne$swim){V $swim}else{$null});turn=$turn;bend=$bend;dig=$dig;attack=$attack;feed=$feed;health=$health;change=$change;ice=$ice;despawn=$spawn.DespawnTime;yaw=$angles.X;rotation=@($r.X,$r.Y,$r.Z,$r.W);height=([single]($box.Max.Y-$box.Min.Y))};state=$state}
  }
  $traces+=,[ordered]@{name="$name-$scenario";template=$name;initial=$initial;frames=$frames};Write-Host "Executed $name $scenario ($Ticks frames)"
 }
}
$result=[ordered]@{format='FISHMODEL24/1';assemblies=$hashes;profiles=$profiles;models=$models;scope='Actual original FishModel.Update/Animate/absolute bones and eye position under declared contexts. Not whole-world AI or original GPU rendering.';traces=$traces}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 40 -Compress))
Write-Host "Exported $($traces.Count) original fish traces"
