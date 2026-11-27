[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/worldfog24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_air_fog_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
Set-Property $texture 'Width' 256;Set-Property $texture 'Height' 256
$blocksTexture=New-Blank 'Game.SubsystemBlocksTexture';Set-Property $blocksTexture 'BlocksTexture' $texture
$animated=New-Blank 'Game.SubsystemAnimatedTextures';Set-Field $animated 'm_subsystemBlocksTexture' $blocksTexture;Set-Property $exSub 'SubsystemAnimatedTextures' $animated
$game.GetType('Game.BlocksManager').GetMethod('CalculateSlotTexCoordTables',$sf).Invoke($null,@())|Out-Null
$game.GetType('Game.LightingManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$pickables=New-ObjectOf 'Game.SubsystemPickables';$projectiles=New-ObjectOf 'Game.SubsystemProjectiles'
foreach($system in @($pickables,$projectiles)){Set-Field $system 'm_subsystemTerrain' $exSub;Set-Field $system 'm_subsystemSky' $viewSky;Set-Field $system 'm_subsystemGameInfo' $info}
$pickable=New-ObjectOf 'Game.Pickable';$pickable.Value=9;$pickable.Count=1;$pickable.Light=15;(Read-Field $pickables 'm_pickables').Add($pickable)
$projectile=New-ObjectOf 'Game.Projectile';$projectile.Value=9;$projectile.Light=15;(Read-Field $projectiles 'm_projectiles').Add($projectile)
$settings.TimeOfYear=[single]0.125;$tod.GetType().GetMethod('UpdateStarts',$flags).Invoke($tod,@())|Out-Null
Set-Property $info 'TotalElapsedGameTime' ([double]240);Set-Property $viewSky 'VisibilityRange' ([single]64)
Set-Field $camera 'm_viewDirection' (Vec3 0 0 -1);Set-Field $camera 'm_viewUp' (Vec3 0 1 0)
$samples=[Collections.Generic.List[object]]::new();$matrixType=$engine.GetType('Engine.Matrix');$vType=$engine.GetType('Engine.Vector3')
$mul=$matrixType.GetMethod('op_Multiply',[type[]]@($matrixType,$matrixType));$look=$matrixType.GetMethod('CreateLookAt',[type[]]@($vType,$vType,$vType));$projection=$matrixType.GetMethod('CreatePerspectiveFieldOfView',[type[]]@([single],[single],[single],[single]))
foreach($intensity in @(0,0.5,1)){foreach($seed in @(0,42)){foreach($height in @(66.5,100)){
 $eye=Vec3 0.5 $height 0.5;Set-Field $camera 'm_viewPosition' $eye
 $view=$look.Invoke($null,@($eye,(Vec3 0.5 $height -0.5),(Vec3 0 1 0)));$proj=$projection.Invoke($null,@([single]1.3089969,[single]1.638889,[single]0.1,[single]1000));$vp=$mul.Invoke($null,@($view,$proj))
 Set-Field $camera 'm_viewFrustum' ([Activator]::CreateInstance($engine.GetType('Engine.BoundingFrustum'),@($vp)))
 Set-Property $weather 'FogSeed' ([int]$seed);Set-Property $weather 'FogIntensity' ([single]$intensity);Set-Property $weather 'FogProgress' ([single]0.3);Set-Property $weather 'PrecipitationIntensity' ([single]0)
 (Sky-Field 'm_primitivesRenderer2d').Clear();try{$viewSky.Draw($camera,-100)}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw}}
 foreach($distance in @(1,8,20,44,47.5,48,49)){foreach($delta in @(0,0.01,2,-5)){
  $p=Vec3 0.5 ([single]($height+$delta)) ([single](0.5-$distance));$pickable.Position=$p;$projectile.Position=$p
  $draws=@();foreach($system in @($pickables,$projectiles)){
   $renderer=Read-Field $system 'm_primitivesRenderer';$renderer.Clear()
   try{$system.Draw($camera,10)}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw}}
   $colors=@();$count=0;foreach($batch in (Read-Field $renderer 'm_allBatches')){for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$count++;$colors+=,[int]$batch.TriangleVertices.Array[$i].Color.A}}
   $alpha=if($count){[int]($colors|Measure-Object -Maximum).Maximum}else{$null}
   $draws+=,[ordered]@{projectile=($system-eq$projectiles);vertices=$count;alpha=$alpha}
  }
  $samples.Add([ordered]@{input=[ordered]@{year=[single]0.125;time=$tod.TimeOfDay;starts=@($tod.DawnStart,$tod.DayStart,$tod.DuskStart,$tod.NightStart);visibility=[single]64;temperature=12;seed=$seed;rain=[single]0;intensity=[single]$intensity;progress=[single]0.3;eye=@($eye.X,$eye.Y,$eye.Z);direction=@(0,0,-1)};point=@($p.X,$p.Y,$p.Z);draws=$draws})
 }}
}}}
$contracts=@();foreach($name in @('AlphaTested','Highlight')){
 $path=Join-Path $root "assets/imported/Shaders/$name.bin";$reader=[IO.BinaryReader]::new([IO.File]::OpenRead($path));try{$vertex=$reader.ReadString();$pixel=$reader.ReadString()}finally{$reader.Dispose()}
 $contracts+=,[ordered]@{name=$name;sha256=(Get-FileHash $path).Hash.ToLowerInvariant();vertex_alpha_fog=$pixel.Contains('u_fogColor * v_color.a');fragment_alpha_fog=$pixel.Contains('u_fogColor * result.a');zero_alpha_discard=$pixel.Contains('result.a <= u_alphaThreshold')}
}
$modelPath=Join-Path $root 'assets/imported/Shaders/ModelPsh.txt';$modelSource=[IO.File]::ReadAllText($modelPath)
$contracts+=,[ordered]@{name='Model';sha256=(Get-FileHash $modelPath).Hash.ToLowerInvariant();fragment_alpha_fog=$modelSource.Contains('u_fogColor * result.a')}
$doc=[ordered]@{format='WORLDFOG24/1';assemblies=$hashes;scope='Actual SubsystemPickables.Draw/SubsystemProjectiles.Draw queued wood-block alpha after real CalculateFog, culling and range fade; stop only at final GPU Flush. Controlled original sky/terrain/camera, no patched game methods. Shader policy facts are read from original shader resources, not an original GPU capture.';contracts=$contracts;samples=$samples.ToArray()}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();samples=$samples.Count;draws=$samples.Count*2}) -Depth 10))
