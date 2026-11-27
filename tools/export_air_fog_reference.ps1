[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/airfog24'),[switch]$SetupOnly)
$airFogSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$info=New-ObjectOf 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$tod=New-ObjectOf 'Game.SubsystemTimeOfDay'
Set-Property $info 'WorldSettings' $settings;Set-Field $tod 'm_subsystemGameInfo' $info
Set-SkyField 'm_subsystemTimeOfDay' $tod;Set-SkyField 'm_subsystemGameInfo' $info;Set-SkyField 'm_fogSeedRandom' (New-ObjectOf 'Game.Random')
Set-SkyField 'DrawSkyEnabled' $false;Set-Field $camera 'm_viewportSize' (Vec2 1180 720)
Set-Property $viewSky 'VisibilityRange' ([single]128)
$getters=@{}
function Sky-Field([string]$name){
 if(!$getters.ContainsKey($name)){
  $field=$viewSky.GetType().GetField($name,$flags);$method=[Reflection.Emit.DynamicMethod]::new('ReadAirFog',[object],[type[]]@([object]),[object].Module,$true);$il=$method.GetILGenerator()
  $il.Emit([Reflection.Emit.OpCodes]::Ldarg_0);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$viewSky.GetType());$il.Emit([Reflection.Emit.OpCodes]::Ldfld,$field)
  if($field.FieldType.IsValueType){$il.Emit([Reflection.Emit.OpCodes]::Box,$field.FieldType)};$il.Emit([Reflection.Emit.OpCodes]::Ret);$getters[$name]=$method.CreateDelegate([Func[object,object]])
 };return $getters[$name].Invoke($viewSky)
}
if($airFogSetupOnly){return}
$samples=[Collections.Generic.List[object]]::new();$chunk=$exTerrain.GetChunkAtCell(0,0)
# The actual air branch requires no fluid at the eye; every queried column is air.
foreach($y in 0..254){$exTerrain.SetCellValueFast(0,$y,0,0)}
foreach($year in @(0.125,0.375,0.625,0.875)){
 $settings.TimeOfYear=[single]$year;$tod.GetType().GetMethod('UpdateStarts',$flags).Invoke($tod,@())|Out-Null
 foreach($phase in @(0.05,0.25,0.5,0.75,0.95)){
  Set-Property $info 'TotalElapsedGameTime' ([double]((($phase-0.3+1)%1)*1200))
  foreach($seed in @(0,42,-9217)){foreach($weatherCase in @(@(0,0,0),@(0.5,0.25,0.2),@(1,0.75,0.6),@(0,1,1))){
   Set-Property $weather 'FogSeed' ([int]$seed);Set-Property $weather 'PrecipitationIntensity' ([single]$weatherCase[0]);Set-Property $weather 'FogIntensity' ([single]$weatherCase[1]);Set-Property $weather 'FogProgress' ([single]$weatherCase[2])
   foreach($height in @(60,85,190)){foreach($direction in @(@(1,0,0),@(-0.6,0.3,0.8))){
    $temperature=if($height-eq190){0}else{12};$chunk.SetTemperatureFast(0,0,$temperature);$exTerrain.SeasonTemperature=0
    $eye=Vec3 0.5 $height 0.5;Set-Field $camera 'm_viewPosition' $eye;Set-Field $camera 'm_viewDirection' (Vec3 $direction[0] $direction[1] $direction[2]);Set-SkyField 'm_viewHazeDensity' ([single]::NaN)
    $renderer=Sky-Field 'm_primitivesRenderer2d';$renderer.Clear()
    try{$viewSky.Draw($camera,-100)}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw}}
    if([single]::IsNaN($viewSky.ViewHazeDensity)){throw 'Original air branch not reached'}
    $probes=@();foreach($delta in @(@(1,0.01,0),@(20,-10,0),@(50,20,0),@(100,100,0),@(0,200,0),@(400,-20,100),@(0,-50,0))){
     $target=Vec3 ([single](0.5+$delta[0])) ([single]($height+$delta[1])) ([single](0.5+$delta[2]))
     $probes+=,[ordered]@{point=@($target.X,$target.Y,$target.Z);factor=$viewSky.CalculateFog($eye,$target);no_haze=$viewSky.CalculateFogNoHaze($eye,$target)}
    }
    $samples.Add([ordered]@{year=[single]$year;time=$tod.TimeOfDay;starts=@($tod.DawnStart,$tod.DayStart,$tod.DuskStart,$tod.NightStart);visibility=[single]128;temperature=$temperature;seed=$seed;rain=[single]$weatherCase[0];intensity=[single]$weatherCase[1];progress=[single]$weatherCase[2];eye=@($eye.X,$eye.Y,$eye.Z);direction=$direction;color=(RGBA $viewSky.ViewFogColor);start=$viewSky.ViewHazeStart;density=$viewSky.ViewHazeDensity;bottom=$viewSky.ViewFogBottom;top=$viewSky.ViewFogTop;fog_density=$viewSky.ViewFogDensity;vertical=$viewSky.VisibilityRangeYMultiplier;probes=$probes})
   }}
  }}
 }
 Write-Host "Captured original air fog year=$year samples=$($samples.Count)"
}
$doc=[ordered]@{format='AIRFOG24/1';assemblies=$hashes;scope='Actual unmodified SubsystemSky.Draw air branch and CalculateFog/CalculateFogNoHaze. Controlled clock, terrain temperature, weather, camera and visibility. Expected GPU Flush exception only after real branch completes. No original device pixels. Nonzero probe vertical deltas avoid original CPU 0/0.';samples=$samples.ToArray()}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();samples=$samples.Count;probes=$samples.Count*7}) -Depth 10))
