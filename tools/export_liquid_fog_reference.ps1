[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/liquidfog24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$getters=@{}
function Get-SkyField([string]$name){
 if(!$getters.ContainsKey($name)){
  $field=$viewSky.GetType().GetField($name,$flags);$method=[Reflection.Emit.DynamicMethod]::new('GetSkyFixture',[object],[type[]]@([object]),[object].Module,$true);$il=$method.GetILGenerator()
  $il.Emit([Reflection.Emit.OpCodes]::Ldarg_0);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$viewSky.GetType());$il.Emit([Reflection.Emit.OpCodes]::Ldfld,$field)
  if($field.FieldType.IsValueType){$il.Emit([Reflection.Emit.OpCodes]::Box,$field.FieldType)};$il.Emit([Reflection.Emit.OpCodes]::Ret);$getters[$name]=$method.CreateDelegate([Func[object,object]])
 };return $getters[$name].Invoke($viewSky)
}
$palette=@();$map=$game.GetType('Game.BlockColorsMap').GetField('Water',$sf).GetValue($null)
foreach($h in 0..15){foreach($t in 0..15){$palette+=,(RGBA ($map.Lookup($t,$h)))}}
$samples=@();$chunk=$exTerrain.GetChunkAtCell(0,0)
Set-Field $camera 'm_viewportSize' (Vec2 1180 720);Set-SkyField 'DrawSkyEnabled' $false
function Sample-Fog([int]$id,[int]$top,[int]$t,[int]$h,[single]$depth,[single]$light,[bool]$enabled=$true){
 $chunk.SetTemperatureFast(0,0,$t);$chunk.SetHumidityFast(0,0,$h);Set-Property $viewSky 'SkyLightIntensity' $light;Set-SkyField 'FogEnabled' $enabled
 $height=$top+[single]0.875;[single]$eyeY=$height+$(if($id-eq92){[single]1}else{[single]0.1})-$depth
 if($eyeY-lt1-or[Math]::Floor($eyeY)-gt$top){return}
 $eye=Vec3 0.5 $eyeY 0.5;Set-Field $camera 'm_viewPosition' $eye;Set-SkyField 'm_viewHazeDensity' ([single]::NaN)
 try{$viewSky.Draw($camera,-100)}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw}}
 if([single]::IsNaN($viewSky.ViewHazeDensity)){throw 'Original liquid fog calculation not reached'}
 $probes=@();foreach($distance in @(0.05,0.1,0.5,1,2,4,8,16,32)){
  $target=Vec3 ([single](0.5+$distance)) ([single]($eyeY+0.02)) 0.5
  $difference=$engine.GetType('Engine.Vector3').GetMethod('op_Subtraction',$sf).Invoke($null,@($eye,$target))
  $probes+=,[ordered]@{distance=$difference.Length();factor=$viewSky.CalculateFog($eye,$target)}
 }
 $script:samples+=,[ordered]@{id=$id;top=$top;temperature=$t;humidity=$h;requested_depth=$depth;eye=@($eye.X,$eye.Y,$eye.Z);sky=$light;enabled=$enabled;water=$viewSky.ViewUnderWaterDepth;magma=$viewSky.ViewUnderMagmaDepth;color=(RGBA $viewSky.ViewFogColor);start=$viewSky.ViewHazeStart;density=$viewSky.ViewHazeDensity;fog_density=$viewSky.ViewFogDensity;bottom=$viewSky.ViewFogBottom;fog_top=$viewSky.ViewFogTop;vertical=$viewSky.VisibilityRangeYMultiplier;sky_visible=(Get-SkyField 'm_viewIsSkyVisible');probes=$probes}
}
foreach($top in @(40,68,220)){
 foreach($y in 0..254){$exTerrain.SetCellValueFast(0,$y,0,$(if($y-ge1-and$y-le$top){18}else{0}))}
 foreach($t in @(0,4,8,12,15)){foreach($h in @(0,4,8,12,15)){foreach($depth in @(0.01,0.1,1,1.99,2,2.01,4,10,15,20,100)){foreach($light in @(0,0.33,0.5,1)){Sample-Fog 18 $top $t $h $depth $light}}}}
 Write-Host "Captured original water fog top=$top"
}
foreach($id in @(92,226,229,232,233)){
 foreach($y in 0..254){$exTerrain.SetCellValueFast(0,$y,0,$(if($y-ge1-and$y-le68){$id}else{0}))}
 foreach($depth in @(0.01,0.1,1,2,4,10,20)){foreach($light in @(0,0.5,1)){Sample-Fog $id 68 12 12 $depth $light}}
 Sample-Fog $id 68 12 12 4 0.5 $false
}
$hashes['Shaders/ModelVsh.txt']=(Get-FileHash (Join-Path $root 'assets/imported/Shaders/ModelVsh.txt')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='LIQUIDFOG24/1';assemblies=$hashes;scope='Actual unmodified SubsystemSky.Draw liquid branches and CalculateFog. Controlled climate/sky intensity, real fluid column and real byte color map. Dependency field-store delegates avoid static GPU initialization; expected exception only after queuing background at Flush. No original GPU image claim; fog probes use nonzero vertical delta to avoid original CPU 0/0 case.';palette=$palette;samples=$samples}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();palette=$palette.Count;samples=$samples.Count;probes=($samples|ForEach-Object{$_.probes.Count}|Measure-Object -Sum).Sum}) -Depth 10))
