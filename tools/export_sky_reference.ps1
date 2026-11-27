[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/sky24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_air_fog_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Set-SkyField 'm_subsystemTime' $clock
Set-SkyField 'm_primitivesRenderer3d' ([Activator]::CreateInstance($engine.GetType('Engine.Graphics.PrimitivesRenderer3D')))
Set-SkyField 'm_cloudsLayerRadii' ([single[]]@(0,0.8,0.95,1))
Set-SkyField 'm_cloudsLayerColors' ([Array]::CreateInstance($engine.GetType('Engine.Color'),5))
$textures=@{}
foreach($name in @('Sun','SkyGlow','Clouds','Moon1','Moon2','Moon3','Moon4','Moon5','Moon6','Moon7','Moon8')){
 $textures[$name]=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
 $hashes["Textures/$name.png"]=(Get-FileHash (Join-Path $root "assets/imported/Textures/$name.png")).Hash.ToLowerInvariant()
}
Set-SkyField 'm_sunTexture' $textures['Sun'];Set-SkyField 'm_glowTexture' $textures['SkyGlow'];Set-SkyField 'm_cloudsTexture' $textures['Clouds']
$moons=[Array]::CreateInstance($engine.GetType('Engine.Graphics.Texture2D'),8);foreach($i in 0..7){$moons[$i]=$textures["Moon$($i+1)"]};Set-SkyField 'm_moonTextures' $moons
$dome=[Activator]::CreateInstance($viewSky.GetType().GetNestedType('SkyDome',$flags),$true)
$fill=$viewSky.GetType().GetMethod('FillSkyVertexBuffer',$flags);$fillIndices=$viewSky.GetType().GetMethod('FillSkyIndexBuffer',$flags)
# Real methods fill managed arrays before reaching deliberately null GPU buffers.
try{$fillIndices.Invoke($viewSky,@($dome))|Out-Null}catch{if($_.Exception.ToString()-notmatch 'NullReferenceException'){throw}}
$indices=@((Read-Field $dome 'Indices')|ForEach-Object{[int]$_});if($indices.Count-ne714-or$indices[-1]-ne15){throw 'Original sky index method did not complete'}
$light=$viewSky.GetType().GetMethod('CalculateLightIntensity',$flags).CreateDelegate([Func[single,single]],$viewSky)
$skyFog=$viewSky.GetType().GetMethod('CalculateSkyFog',$flags)
$moonUpdate=$viewSky.GetType().GetMethod('UpdateMoonPhase',$flags)
$cloudDraw=$viewSky.GetType().GetMethod('DrawClouds',$flags);$bodyDraw=$viewSky.GetType().GetMethod('DrawSunAndMoon',$flags)
$matrixType=$engine.GetType('Engine.Matrix');$vectorType=$engine.GetType('Engine.Vector3')
$multiply=$matrixType.GetMethod('op_Multiply',[type[]]@($matrixType,$matrixType));$transform=$vectorType.GetMethod('Transform',[type[]]@($vectorType,$matrixType))
function Snapshot-SkyBatches {
 $result=@();foreach($batch in (Read-Field (Sky-Field 'm_primitivesRenderer3d') 'm_allBatches')){
  if($batch.TriangleVertices.Count-eq0){continue}
  $name=@($textures.Keys|Where-Object{[object]::ReferenceEquals($textures[$_],$batch.Texture)})
  if($name.Count-ne1){throw 'Unknown original sky texture'}
  $vertices=@();for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$vertices+=,[ordered]@{p=@($v.Position.X,$v.Position.Y,$v.Position.Z);uv=@($v.TexCoord.X,$v.TexCoord.Y);color=(RGBA $v.Color)}}
  $ii=@();for($i=0;$i-lt$batch.TriangleIndices.Count;$i++){$ii+=,[int]$batch.TriangleIndices.Array[$i]}
  $result+=,[ordered]@{texture=$name[0];layer=$batch.Layer;depth_write=$batch.DepthStencilState.DepthBufferWriteEnable;source_blend=[int]$batch.BlendState.ColorSourceBlend;destination_blend=[int]$batch.BlendState.ColorDestinationBlend;vertices=$vertices;indices=$ii}
 };return ,@($result|Sort-Object texture)
}
$samples=[Collections.Generic.List[object]]::new();$chunk=$exTerrain.GetChunkAtCell(0,0)
foreach($year in @(0.125,0.375,0.625,0.875)){
 $settings.TimeOfYear=[single]$year;$tod.GetType().GetMethod('UpdateStarts',$flags).Invoke($tod,@())|Out-Null
 foreach($phase in @(0.05,0.15,0.2,0.25,0.3,0.5,0.7,0.75,0.8,0.85,0.95)){
  Set-Property $info 'TotalElapsedGameTime' ([double]((($phase-0.3+1)%1)*1200));$moonUpdate.Invoke($viewSky,@())|Out-Null
  Set-Property $viewSky 'SkyLightIntensity' $light.Invoke([single]$tod.TimeOfDay)
  foreach($weatherCase in @(@(0,0,0),@(0.5,0,0),@(1,0,0),@(0,1,0))){
   Set-Property $weather 'FogSeed' ([int]0);Set-Property $weather 'PrecipitationIntensity' ([single]$weatherCase[0]);Set-Property $weather 'FogIntensity' ([single]$weatherCase[1]);Set-Property $weather 'FogProgress' ([single]$weatherCase[2])
   foreach($eyeArray in @(@(0.5,66.5,6.5),@(1900.25,100,-3040.5))){
    $eye=Vec3 $eyeArray[0] $eyeArray[1] $eyeArray[2];Set-Field $camera 'm_viewPosition' $eye
    $direction=Vec3 0.2 0.3 -0.9
    if($eye.Y-lt90){
     [single]$angle=([single][Math]::PI*[single]2)*([single]$tod.TimeOfDay-[single]$tod.Midday)
     $season=$viewSky.GetType().GetMethod('CalculateSeasonAngle',$flags).Invoke($viewSky,@())
     $rz=$matrixType.GetMethod('CreateRotationZ',[type[]]@([single])).Invoke($null,@([single](-$angle)));$rx=$matrixType.GetMethod('CreateRotationX',[type[]]@([single])).Invoke($null,@([single]$season))
     $rotation=$multiply.Invoke($null,@($rz,$rx));$direction=$transform.Invoke($null,@((Vec3 0 1 0),$rotation))
     if($viewSky.SkyLightIntensity-lt0.5){$direction=Vec3 (-$direction.X) (-$direction.Y) (-$direction.Z)}
    }
    Set-Field $camera 'm_viewDirection' $direction
    $t=if($eye.Y-lt90){12}else{0};$eyeChunk=$exTerrain.GetChunkAtCell([int][Math]::Floor($eye.X),[int][Math]::Floor($eye.Z));if(!$eyeChunk){$eyeChunk=$exTerrain.AllocateChunk([int][Math]::Floor($eye.X/16),[int][Math]::Floor($eye.Z/16))}
    $eyeChunk.SetTemperatureFast(([int][Math]::Floor($eye.X)-band15),([int][Math]::Floor($eye.Z)-band15),$t)
    $gameTime=[double]$(if($eye.Y-lt90){1234.125}else{-100.375});Set-Field $clock 'm_gameTime' $gameTime
    (Sky-Field 'm_primitivesRenderer2d').Clear()
    try{$viewSky.Draw($camera,-100)}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw}}
    try{$fill.Invoke($viewSky,@($dome,[single]$tod.TimeOfDay,[single]$weatherCase[0],[int]$t))|Out-Null}catch{if($_.Exception.ToString()-notmatch 'NullReferenceException'){throw}}
    $vertices=@();foreach($v in (Read-Field $dome 'Vertices')){$vertices+=,[ordered]@{p=@($v.Position.X,$v.Position.Y,$v.Position.Z);color=(RGBA $v.Color)}}
    if($vertices[-1].color[3]-ne255){throw 'Original sky vertex method did not complete'}
    (Sky-Field 'm_primitivesRenderer3d').Clear();$cloudDraw.Invoke($viewSky,@($camera))|Out-Null;$bodyDraw.Invoke($viewSky,@($camera))|Out-Null
    $samples.Add([ordered]@{input=[ordered]@{year=[single]$year;time=$tod.TimeOfDay;starts=@($tod.DawnStart,$tod.DayStart,$tod.DuskStart,$tod.NightStart);visibility=[single]128;temperature=$t;seed=0;rain=[single]$weatherCase[0];intensity=[single]$weatherCase[1];progress=[single]$weatherCase[2];eye=@($eye.X,$eye.Y,$eye.Z);direction=@($direction.X,$direction.Y,$direction.Z)};game_time=$gameTime;sky_light=$viewSky.SkyLightIntensity;moon=$viewSky.MoonPhase;sky_fog=$skyFog.Invoke($viewSky,@($eye));fog_color=(RGBA $viewSky.ViewFogColor);vertices=$vertices;batches=(Snapshot-SkyBatches)})
   }
  }
 }
 Write-Host "Captured original sky year=$year samples=$($samples.Count)"
}
$doc=[ordered]@{format='SKY24/1';assemblies=$hashes;scope='Actual unmodified FillSkyVertexBuffer/FillSkyIndexBuffer managed arrays before expected null GPU-buffer boundary; actual DrawClouds and DrawSunAndMoon queued batches, with real climate/time/fog methods and controlled textures. No patched methods, no original device image. Stars, lightning and DrawSkydome cache gates are not captured.';indices=$indices;samples=$samples.ToArray()}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();samples=$samples.Count;sky_vertices=$samples.Count*128;indices=$indices.Count}) -Depth 10))
