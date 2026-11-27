[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/lightning24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_air_fog_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function V($v){return ,@($v.X,$v.Y,$v.Z)}
Set-SkyField 'm_subsystemTime' $clock
$renderer=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.PrimitivesRenderer3D'));Set-SkyField 'm_primitivesRenderer3d' $renderer
$draw=$viewSky.GetType().GetMethod('DrawLightning',$flags);$width=1180
$display=$engine.GetType('Engine.Graphics.Display');$display.GetProperty('Viewport').SetValue($null,[Activator]::CreateInstance($engine.GetType('Engine.Graphics.Viewport'),@([int]0,[int]0,[int]$width,[int]720,[single]0,[single]1)))
$vp=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null);$vp.M44=[single]100;$projection=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null);$projection.M11=[single]0.8
Write-Host ('Matrix before capture '+$projection.M11+' VP '+$vp.M44)
Set-Field $camera 'm_viewProjectionMatrix' $vp;Set-Field $camera 'm_projectionMatrix' $projection
$cases=@(
 @{name='full';position=@(20,64,30);brightness=1;seed=42;density=0;direction=@(0,0,1)},
 @{name='half-oblique';position=@(-100,65,-300);brightness=.5;seed=-9217;density=0;direction=@(.6,.2,.8)},
 @{name='fewer-than-one';position=@(20,64,30);brightness=.0333333;seed=42;density=0;direction=@(0,0,1)},
 @{name='one-loop';position=@(20,64,30);brightness=.03333334;seed=42;density=0;direction=@(0,0,1)},
 @{name='height-fog';position=@(20,64,30);brightness=.7;seed=2;density=.0002;direction=@(0,0,1)},
 @{name='opaque-fog-underwater';position=@(20,240,30);brightness=1;seed=0;density=.01;underwater=$true;direction=@(0,0,1)}
)
$output=@()
foreach($case in $cases){
 $renderer.Clear();$r=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$case.seed));Set-SkyField 'm_random' $r
 Set-SkyField 'm_lightningStrikePosition' (Vec3 $case.position[0] $case.position[1] $case.position[2]);Set-SkyField 'm_lightningStrikeBrightness' ([single]$case.brightness)
 Set-SkyField 'm_viewFogBottom' ([single]70);Set-SkyField 'm_viewFogTop' ([single]100);Set-SkyField 'm_viewFogDensity' ([single]$case.density);Set-SkyField '<VisibilityRangeYMultiplier>k__BackingField' ([single]1)
 Set-SkyField '<ViewUnderWaterDepth>k__BackingField' ([single]$(if($case.underwater){1}else{0}))
 $eye=Vec3 0 66 0;Set-Field $camera 'm_viewPosition' $eye;Set-Field $camera 'm_viewDirection' (Vec3 $case.direction[0] $case.direction[1] $case.direction[2]);Set-Field $clock 'm_gameTime' ([double]2);Set-Field $clock 'm_gameTimeDelta' ([single](1./30))
 $fog=$viewSky.GetType().GetMethod('CalculateSkyFog',$flags).Invoke($viewSky,@($eye));$draw.Invoke($viewSky,@($camera))|Out-Null
 $vertices=@();$indices=@();$states=@();foreach($batch in (Read-Field $renderer 'm_allBatches')){if($batch.LineVertices.Count-eq0){continue};foreach($i in 0..($batch.LineVertices.Count-1)){$v=$batch.LineVertices.Array[$i];$vertices+=,[ordered]@{p=(V $v.Position);color=(RGBA $v.Color)}};foreach($i in 0..($batch.LineIndices.Count-1)){$indices+=,[int]$batch.LineIndices.Array[$i]};$states+=,[ordered]@{layer=$batch.Layer;depth_write=$batch.DepthStencilState.DepthBufferWriteEnable;source_blend=[int]$batch.BlendState.ColorSourceBlend;destination_blend=[int]$batch.BlendState.ColorDestinationBlend}}
 $output+=,[ordered]@{input=[ordered]@{name=$case.name;seed=[int]$case.seed;position=$case.position;brightness=[single]$case.brightness;direction=$case.direction;density=[single]$case.density;underwater=[bool]$case.underwater};time=2;dt=[single](1./30);width=$width;projection_x=$projection.M11;clip_w=$vp.M44;sky_fog=$fog;vertices=$vertices;indices=$indices;states=$states;random_after=$r.State;brightness_after=(Sky-Field 'm_lightningStrikeBrightness');position_after=$(if(Sky-Field 'm_lightningStrikePosition'){V (Sky-Field 'm_lightningStrikePosition')}else{$null})}
}

$colors=@();$skyColor=$viewSky.GetType().GetMethod('CalculateSkyColor',$flags)
Set-SkyField 'm_viewFogDensity' ([single]0);Set-Property $weather 'PrecipitationIntensity' ([single]0.6)
foreach($year in @(0.125,0.625)){
 $settings.TimeOfYear=[single]$year;$tod.GetType().GetMethod('UpdateStarts',$flags).Invoke($tod,@())|Out-Null
 foreach($phase in @(0.1,0.5,0.95)){
  Set-Property $info 'TotalElapsedGameTime' ([double]((($phase-0.3+1)%1)*1200))
  foreach($flash in @(0,0.25,0.5,1)){
   Set-SkyField 'm_lightningStrikePosition' (Vec3 20 64 30);Set-SkyField 'm_lightningStrikeBrightness' ([single]$flash)
   foreach($direction in @(@(1,0,0),@(0,1,0),@(-0.6,0.3,0.8))){
    $c=$skyColor.Invoke($viewSky,@((Vec3 $direction[0] $direction[1] $direction[2]),[int]12))
    $colors+=,[ordered]@{input=[ordered]@{year=[single]$year;time=$tod.TimeOfDay;starts=@($tod.DawnStart,$tod.DayStart,$tod.DuskStart,$tod.NightStart);visibility=128;temperature=12;seed=42;rain=[single]0.6;intensity=0;progress=0;flash=[single]$flash;eye=@(0,66,0);direction=$direction};color=(RGBA $c)}
   }
  }
 }
}
$doc=[ordered]@{format='LIGHTNING-DRAW24/1';assemblies=$hashes;scope='Actual unmodified DrawLightning completed, managed line vertices/indices and depth/blend state, original Gaussian jitter and post-draw decay. Controlled camera matrices/fog; no GPU flush or original pixels.';samples=$output;colors=$colors}
$file=Join-Path $OutputDirectory 'draw.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()

$manifest=Get-Content (Join-Path $OutputDirectory 'manifest.json') -Raw|ConvertFrom-Json -AsHashtable;$manifest['draw_sha256']=(Get-FileHash $file).Hash.ToLowerInvariant();$manifest['draw_samples']=$output.Count;$manifest['flash_colors']=$colors.Count;[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
