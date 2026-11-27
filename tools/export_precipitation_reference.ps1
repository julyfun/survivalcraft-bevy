[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/precipitation24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
foreach($name in @('RainParticle','SnowParticle','RainSplashParticle','SnowSplashParticle')){
 $texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Textures/$name",$texture))|Out-Null
}
Set-Field $widget 'm_activeCamera' $camera
Initialize-ReferenceShapes
$cases=@()
foreach($name in @('rain','snow','water','roof','camera_y','turn_away','type_change','fade','thin_top_slab','thin_bottom_slab','thin_top_stair','thin_bottom_stair')){
 $kind=if($name-eq'snow'){1}else{0};$terrain=$exTerrain
 foreach($y in 64..76){$terrain.SetCellValueFast(0,$y,0,0)}
 $below=0;$value=if($name-eq'water'){18}elseif($name-like'thin_*'){120}else{3};$top=if($name-eq'roof'){73}elseif($name-like'thin_*'){65}else{64};$terrain.SetCellValueFast(0,$top,0,$value)
 if($name-like'thin_*'){$below=switch($name){'thin_top_slab'{52-bor(1-shl14)};'thin_bottom_slab'{52};'thin_top_stair'{48-bor(4-shl14)};'thin_bottom_stair'{48}};$terrain.SetCellValueFast(0,$top-1,0,$below)}
 $chunk=$terrain.GetChunkAtCell(0,0);$chunk.SetTemperatureFast(0,0,12);$chunk.SetHumidityFast(0,0,12);$chunk.SetTopHeightFast(0,0,$top);$terrain.SeasonTemperature=if($kind){-24}else{0}
 Set-Property $weather 'PrecipitationIntensity' ([single]1);Set-Property $weather 'SubsystemTime' $clock;Set-Property $weather 'SubsystemSky' $sky
 Set-Property $weather 'RainSplashParticleSystem' (New-ObjectOf 'Game.RainSplashParticleSystem');Set-Property $weather 'SnowSplashParticleSystem' (New-ObjectOf 'Game.SnowSplashParticleSystem')
 Set-Field $weather.RainSplashParticleSystem 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]43)))
 Set-Field $weather.SnowSplashParticleSystem 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]44)))
 $white=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@([int]203,[int]203,[int]203));Set-Property $weather 'RainColor' $white;Set-Property $weather 'SnowColor' $white
 Set-Property $sky 'SkyLightIntensity' ([single]0.76);Set-Field $clock 'm_gameTime' ([double]0)
 $rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));$point=[Activator]::CreateInstance($engine.GetType('Engine.Point2'),@([int]0,[int]0))
 $system=[Activator]::CreateInstance($game.GetType('Game.PrecipitationShaftParticleSystem'),@($widget,$weather,$rng,$point));$particles=New-ObjectOf 'Game.SubsystemParticles';Set-Field $system 'SubsystemParticles' $particles;$renderer=$particles.PrimitivesRenderer
 $frames=@();$dt=[single](1./30);$time=[double]0
 foreach($i in 0..239){
  $time+=[double]$dt;Set-Field $clock 'm_gameTime' $time
  $y=if($name-eq'camera_y'){[single](67+2*[Math]::Sin($i/20.))}else{[single]67}
  $forward=if($name-eq'turn_away'-and$i-ge60-and$i-lt160){@(0,0,1)}else{@(0,0,-1)}
  $intensity=if($name-eq'fade'-and$i-ge60){[single]0}else{[single]1};Set-Property $weather 'PrecipitationIntensity' $intensity
  if($name-eq'type_change'-and$i-ge90){$terrain.SeasonTemperature=-24}
  Set-Field $camera 'm_viewPosition' (Vec3 0.5 $y 3.5);Set-Field $camera 'm_viewDirection' (Vec3 $forward[0] $forward[1] $forward[2]);Set-Field $camera 'm_viewUp' (Vec3 0 1 0)
  $system.Simulate($dt)|Out-Null;$renderer.Clear();$system.Draw($camera)
  $state=@();foreach($p in (Read-Field $system 'm_particles')){$state+=,[ordered]@{active=$p.IsActive;splash=$p.GenerateSplash;slot=[int]$p.TextureSlot;position=@($p.Position.X,$p.Position.Y,$p.Position.Z);speed=$p.Speed;limit=$p.YLimit;uv=@(@($p.TexCoord1.X,$p.TexCoord1.Y),@($p.TexCoord2.X,$p.TexCoord2.Y),@($p.TexCoord3.X,$p.TexCoord3.Y),@($p.TexCoord4.X,$p.TexCoord4.Y))}}
  $frames+=,[ordered]@{time=$time;camera=@([single]0.5,$y,[single]3.5);forward=$forward;intensity=$intensity;season_temperature=$terrain.SeasonTemperature;kind=[int](Read-Field $system 'm_precipitationType');particles=$state;visible=(Read-Field $system 'm_isVisible');empty=(Read-Field $system 'm_isEmpty');last_y=(Read-Field $system 'm_lastViewY');to_create=(Read-Field $system 'm_toCreate');last_update=(Read-Field $system 'm_lastUpdateTime');last_sky=(Read-Field $system 'm_lastSkylightIntensity');needs_init=(Read-Field $system 'm_needsInitialize');random=$rng.State;vertices=(Capture-Batch $renderer)}
 }
 $cases+=,[ordered]@{name=$name;initial_kind=$kind;seed=42;dt=$dt;top=$top;top_value=$value;below_value=$below;sky=[single]0.76;color=@(203,203,203,255);frames=$frames};Write-Host "Captured original precipitation particles $name"
}
$doc=[ordered]@{format='PRECIPITATION24/1';assemblies=$hashes;scope='Actual shaft constructor, Simulate, RaycastParticle and Draw with controlled terrain/camera/clocks and real seeded random. Real splash dependencies are instantiated but secondary splash lifetimes/device output are not captured. Queued original 3D vertices before GPU flush.';cases=$cases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
