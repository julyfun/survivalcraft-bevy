[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/death24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_health_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraModels @('Cow','Horse') -ExtraOnly
$get=$engine.GetType('Engine.Content.ContentCache').GetMethods()|Where-Object{$_.Name-eq'Get'-and!$_.IsGenericMethod-and$_.GetParameters().Count-eq2}|Select-Object -First 1
function M($m){return ,@($m.M11,$m.M12,$m.M13,$m.M14,$m.M21,$m.M22,$m.M23,$m.M24,$m.M31,$m.M32,$m.M33,$m.M34,$m.M41,$m.M42,$m.M43,$m.M44)}
$results=@();$models=[ordered]@{}
foreach($name in @('Cow','Horse')){
 Setup-Health @{template=$name;health=0};Set-Property $hc 'ComponentHealth' $h
 $model=$get.Invoke($null,@("Models/$name",$true));$four=New-ObjectOf 'Game.ComponentFourLeggedModel';Set-Property $four 'Model' $model
 Set-Field $four 'm_componentCreature' $hc;Set-Field $four 'm_componentFrame' $clothingBody
 $manager=$game.GetType('Game.DatabaseManager');$vd=$manager.GetMethod('FindEntityValuesDictionary').Invoke($null,@($name,$true));Set-Property $clothingBody 'BoxSize' $vd['Body']['BoxSize']
 $bones=@();foreach($bone in $model.Bones){$bones+=,[ordered]@{name=$bone.Name;parent=$(if($bone.ParentBone){$bone.ParentBone.Index}else{-1});rest=(M $bone.Transform)}};$models[$name]=$bones
 $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewMatrix' ($engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null))
 foreach($phase in @(0,.1,.5,1)){foreach($yaw in @(0,.65,3.1415927)){foreach($offset in @(0,1,-1)){
  Set-Property $four 'DeathPhase' ([single]$phase);Set-Property $four 'DeathCauseOffset' (Vec3 $offset 0 0)
  $clothingBody.Position=Vec3 .5 65 .5;$clothingBody.Rotation=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle',[type[]]@($v3,[single])).Invoke($null,@((Vec3 0 1 0),[single]$yaw))
  $angles=[single[]]@(.2,-.15,.3,-.4);foreach($i in 1..4){Set-Field $four "m_legAngle$i" $angles[$i-1]}
  $four.GetType().GetMethod('AnimateCreature',$flags).Invoke($four,@())|Out-Null;$four.CalculateAbsoluteBonesTransforms($camera)
  $transforms=@();foreach($bone in $model.Bones){$transforms+=,(M $four.AbsoluteBoneTransformsForCamera[$bone.Index])}
  $results+=,[ordered]@{model=$name;phase=[single]$phase;yaw=[single]$yaw;offset=[single]$offset;height=$clothingBody.BoxSize.Y;angles=$angles;absolute=$transforms}
 }}}
}
$doc=[ordered]@{format='CORPSEPOSE24/1';assemblies=$hashes;scope='Actual unmodified FourLeggedModel.AnimateCreature death branch plus ComponentModel.CalculateAbsoluteBonesTransforms/ProcessBoneHierarchy on original CPU model bones. Declared phase/yaw/offset/leg-angle/body inputs, identity camera. Does not execute full Update/gait/AI, original GPU, creature material fade or attack attribution.';models=$models;cases=$results}
$file=Join-Path $OutputDirectory 'corpse.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 22 -Compress));[IO.File]::WriteAllText((Join-Path $OutputDirectory 'corpse-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$results.Count;bones=6*$results.Count}) -Depth 6))
