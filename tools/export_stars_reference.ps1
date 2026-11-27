[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/stars24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_air_fog_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
# A real offscreen D3D11 WARP device executes the unchanged game upload/draw
# methods. No native window, game method replacement or CIL rewriting.
$dx=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.dll'))
$dx11=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.Direct3D11.dll'))
$deviceType=$dx11.GetType('SharpDX.Direct3D11.Device');$driver=$dx.GetType('SharpDX.Direct3D.DriverType');if(!$driver){$driver=$dx11.GetType('SharpDX.Direct3D.DriverType')}
$native=$deviceType.GetConstructor([type[]]@($driver)).Invoke(@([Enum]::Parse($driver,'Warp')))
$d2=$deviceType.GetMethods()|Where-Object{$_.Name-eq'QueryInterface'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq0}|Select-Object -First 1
$device2=$d2.MakeGenericMethod($dx11.GetType('SharpDX.Direct3D11.Device2')).Invoke($native,@())
$context=$device2.ImmediateContext2;$wrapper=$engine.GetType('Engine.Graphics.Wrapper');$wrapper.GetField('Device',$sf).SetValue($null,$device2);$wrapper.GetField('Context',$sf).SetValue($null,$context)
$ve=$engine.GetType('Engine.Graphics.VertexElement');$vd=$engine.GetType('Engine.Graphics.VertexDeclaration');$vf=$engine.GetType('Engine.Graphics.VertexElementFormat');$vs=$engine.GetType('Engine.Graphics.VertexElementSemantic');$elements=[Array]::CreateInstance($ve,3)
$i=0;foreach($spec in @(@(0,'Vector3','Position'),@(12,'Vector2','TextureCoordinate'),@(20,'NormalizedByte4','Color'))){$elements[$i]=[Activator]::CreateInstance($ve,@([int]$spec[0],[Enum]::Parse($vf,$spec[1]),[Enum]::Parse($vs,$spec[2])));$i++}
$declaration=[Activator]::CreateInstance($vd,@(,$elements));$vb=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.VertexBuffer'),@($declaration,1000));$ib=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.IndexBuffer'),@([Enum]::Parse($engine.GetType('Engine.Graphics.IndexFormat'),'SixteenBits'),1500))
Set-SkyField 'm_starsVertexBuffer' $vb;Set-SkyField 'm_starsIndexBuffer' $ib
$viewSky.GetType().GetMethod('FillStarsBuffers',$flags).Invoke($viewSky,@())|Out-Null
function Read-GpuBuffer($buffer,[int]$length){
 $description=[Activator]::CreateInstance($dx11.GetType('SharpDX.Direct3D11.BufferDescription'));$description.SizeInBytes=$length;$description.Usage=[Enum]::Parse($dx11.GetType('SharpDX.Direct3D11.ResourceUsage'),'Staging');$description.CpuAccessFlags=[Enum]::Parse($dx11.GetType('SharpDX.Direct3D11.CpuAccessFlags'),'Read')
 $staging=[Activator]::CreateInstance($dx11.GetType('SharpDX.Direct3D11.Buffer'),@($device2,$description));$source=Read-Field $buffer 'm_buffer';$context.CopyResource($source,$staging)
 $resource=$dx11.GetType('SharpDX.Direct3D11.Resource');$mode=$dx11.GetType('SharpDX.Direct3D11.MapMode');$mapFlags=$dx11.GetType('SharpDX.Direct3D11.MapFlags')
 $map=$context.GetType().GetMethod('MapSubresource',[type[]]@($resource,[int],$mode,$mapFlags));$box=$map.Invoke($context,@($staging,0,[Enum]::Parse($mode,'Read'),[Enum]::Parse($mapFlags,'None')))
 try{$raw=[byte[]]::new($length);[Runtime.InteropServices.Marshal]::Copy($box.DataPointer,$raw,0,$length);return ,$raw}finally{$context.UnmapSubresource($staging,0);$staging.Dispose()}
}
$vertexBytes=Read-GpuBuffer $vb 24000;$indexBytes=Read-GpuBuffer $ib 3000
$vertices=@();$reader=[IO.BinaryReader]::new([IO.MemoryStream]::new($vertexBytes))
for($i=0;$i-lt1000;$i++){$vertices+=,[ordered]@{p=@($reader.ReadSingle(),$reader.ReadSingle(),$reader.ReadSingle());uv=@($reader.ReadSingle(),$reader.ReadSingle());color=@($reader.ReadByte(),$reader.ReadByte(),$reader.ReadByte(),$reader.ReadByte())}};$reader.Dispose()
$indices=@();$reader=[IO.BinaryReader]::new([IO.MemoryStream]::new($indexBytes));for($i=0;$i-lt1500;$i++){$indices+=,[int]$reader.ReadUInt16()};$reader.Dispose()
$target=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.RenderTarget2D'),@(1180,720,1,[Enum]::Parse($engine.GetType('Engine.Graphics.ColorFormat'),'Rgba8888'),[Enum]::Parse($engine.GetType('Engine.Graphics.DepthFormat'),'Depth24Stencil8')))
$displayType=$engine.GetType('Engine.Graphics.Display');$displayType.GetProperty('RenderTarget').SetValue($null,$target)
$imageStream=[IO.File]::OpenRead((Join-Path $root 'assets/imported/Textures/Star.png'));try{$image=$engine.GetType('Engine.Media.Image').GetMethod('Load',[type[]]@([IO.Stream])).Invoke($null,@($imageStream))}finally{$imageStream.Dispose()}
$starTexture=$engine.GetType('Engine.Graphics.Texture2D').GetMethod('Load',[type[]]@($engine.GetType('Engine.Media.Image'),[int])).Invoke($null,@($image,1));$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/Star',$starTexture))|Out-Null
$hashes['Textures/Star.png']=(Get-FileHash (Join-Path $root 'assets/imported/Textures/Star.png')).Hash.ToLowerInvariant()
function Matrix-Rows($m){return ,@(@($m.M11,$m.M12,$m.M13,$m.M14),@($m.M21,$m.M22,$m.M23,$m.M24),@($m.M31,$m.M32,$m.M33,$m.M34),@($m.M41,$m.M42,$m.M43,$m.M44))}
$matrixType=$engine.GetType('Engine.Matrix');$vectorType=$engine.GetType('Engine.Vector3')
$look=$matrixType.GetMethod('CreateLookAt',[type[]]@($vectorType,$vectorType,$vectorType));$projection=$matrixType.GetMethod('CreatePerspectiveFieldOfView',[type[]]@([single],[single],[single],[single])).Invoke($null,@([single]1.3089969,[single](1180./720),[single]0.1,[single]2400))
$draw=$viewSky.GetType().GetMethod('DrawStars',$flags);$light=$viewSky.GetType().GetMethod('CalculateLightIntensity',$flags);$skyFog=$viewSky.GetType().GetMethod('CalculateSkyFog',$flags);$seasonAngle=$viewSky.GetType().GetMethod('CalculateSeasonAngle',$flags)
$clear=$displayType.GetMethod('Clear',[type[]]@([Nullable``1].MakeGenericType($engine.GetType('Engine.Color')),[Nullable[single]],[Nullable[int]]));$black=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@(0,0,0,255))
$shader=$viewSky.GetType().GetField('m_shaderTextured',$sf).GetValue($null);$parameter=$shader.GetParameter('u_color');$colorPointer=Read-Field $parameter 'VsBufferPtr'
Set-Property $viewSky 'VisibilityRange' ([single]128);Set-Property $weather 'FogSeed' ([int]0);Set-Property $weather 'FogProgress' ([single]0)
Set-Field $camera 'm_viewUp' (Vec3 0 1 0);Set-Field $camera 'm_viewProjectionMatrix' $identity
# Exercise DrawStars' own missing-buffer allocation/FillStarsBuffers branch.
$vb.Dispose();$ib.Dispose();Set-SkyField 'm_starsVertexBuffer' $null;Set-SkyField 'm_starsIndexBuffer' $null;Set-SkyField 'm_starsVertexDeclaration' $declaration
$samples=[Collections.Generic.List[object]]::new();$captures=@();$allocationVerified=$false
# The signed-coordinate camera must query actual recorded climate, rather
# than a missing chunk's implicit zero temperature.
$eyeChunk=$exTerrain.GetChunkAtCell(1900,-3041);if(!$eyeChunk){$eyeChunk=$exTerrain.AllocateChunk(118,-191)};$eyeChunk.SetTemperatureFast(12,15,12)
foreach($year in @(0.125,0.375,0.625,0.875)){
 $settings.TimeOfYear=[single]$year;$tod.GetType().GetMethod('UpdateStarts',$flags).Invoke($tod,@())|Out-Null
 foreach($phase in @(0.05,0.15,0.2,0.25,0.3,0.5,0.7,0.75,0.8,0.85,0.95)){
  Set-Property $info 'TotalElapsedGameTime' ([double]((($phase-0.3+1)%1)*1200))
  foreach($rain in @(0,0.5,0.89,0.9,0.900001,1)){foreach($fogIntensity in @(0,1)){foreach($height in @(66.5,100)){
   $eye=Vec3 1900.25 $height -3040.5;Set-Field $camera 'm_viewPosition' $eye
   Set-Property $weather 'PrecipitationIntensity' ([single]$rain);Set-Property $weather 'FogIntensity' ([single]$fogIntensity)
   $angle=[single]$seasonAngle.Invoke($viewSky,@());$direction=Vec3 0 ([single](-[Math]::Sin($angle))) ([single][Math]::Cos($angle));Set-Field $camera 'm_viewDirection' $direction
   $viewSky.Draw($camera,-100)
   $clear.Invoke($null,@($black,[single]1,$null))|Out-Null
   $before=$displayType.GetProperty('Statistics').GetValue($null).UserDrawCallsCount;$draw.Invoke($viewSky,@($camera))|Out-Null;$after=$displayType.GetProperty('Statistics').GetValue($null).UserDrawCallsCount
   $visible=$after-gt$before;$color=$null;$matrix=$null
   if($visible){$values=[single[]]::new(4);[Runtime.InteropServices.Marshal]::Copy($colorPointer,$values,0,4);$color=$values;$matrix=Matrix-Rows $shader.Transforms.World[0];if(![single]::IsFinite($color[3])){throw 'Original star alpha not finite'}}
   if(!$allocationVerified){$newVertex=Read-GpuBuffer (Sky-Field 'm_starsVertexBuffer') 24000;$newIndex=Read-GpuBuffer (Sky-Field 'm_starsIndexBuffer') 3000;if([Convert]::ToBase64String($newVertex)-ne[Convert]::ToBase64String($vertexBytes)-or[Convert]::ToBase64String($newIndex)-ne[Convert]::ToBase64String($indexBytes)){throw 'Original star allocation changed geometry'};$allocationVerified=$true}
   $index=$samples.Count
   $samples.Add([ordered]@{input=[ordered]@{year=[single]$year;time=$tod.TimeOfDay;starts=@($tod.DawnStart,$tod.DayStart,$tod.DuskStart,$tod.NightStart);visibility=[single]128;temperature=12;seed=0;rain=[single]$rain;intensity=[single]$fogIntensity;progress=[single]0;eye=@($eye.X,$eye.Y,$eye.Z);direction=@($direction.X,$direction.Y,$direction.Z)};sky_light=$light.Invoke($viewSky,@([single]$tod.TimeOfDay));sky_fog=$skyFog.Invoke($viewSky,@($eye));visible=$visible;color=$color;world=$matrix;depth_write=$displayType.GetProperty('DepthStencilState').GetValue($null).DepthBufferWriteEnable;source_blend=$(if($visible){[int]$displayType.GetProperty('BlendState').GetValue($null).ColorSourceBlend}else{$null});destination_blend=$(if($visible){[int]$displayType.GetProperty('BlendState').GetValue($null).ColorDestinationBlend}else{$null})})
   if($phase-eq0.05-and$rain-in@(0,0.89,0.900001)-and$fogIntensity-eq0-and$height-eq100){
    # The export above reads the actual rotation/translation with identity VP.
    # Render the same unchanged DrawStars again with a real camera projection.
    $targetPoint=Vec3 ([single]($eye.X+$direction.X)) ([single]($eye.Y+$direction.Y)) ([single]($eye.Z+$direction.Z));$view=$look.Invoke($null,@($eye,$targetPoint,(Vec3 0 1 0)));$vp=$matrixType.GetMethod('op_Multiply',[type[]]@($matrixType,$matrixType)).Invoke($null,@($view,$projection));Set-Field $camera 'm_viewProjectionMatrix' $vp
    $clear.Invoke($null,@($black,[single]1,$null))|Out-Null;$draw.Invoke($viewSky,@($camera))|Out-Null
    $path=Join-Path $OutputDirectory "original-warp-$index.png";$stream=[IO.File]::Create($path);try{$engine.GetType('Engine.Graphics.RenderTarget2D').GetMethod('Save',[type[]]@($engine.GetType('Engine.Graphics.RenderTarget2D'),[IO.Stream],$engine.GetType('Engine.Media.ImageFileFormat'),[bool])).Invoke($null,@($target,$stream,[Enum]::Parse($engine.GetType('Engine.Media.ImageFileFormat'),'Png'),$true))|Out-Null}finally{$stream.Dispose()};Set-Field $camera 'm_viewProjectionMatrix' $identity
    $captures+=,[ordered]@{sample=$index;file="original-warp-$index.png";sha256=(Get-FileHash $path).Hash.ToLowerInvariant();size=@(1180,720);fov=75;scope='Actual unmodified DrawStars and original Engine Unlit shader/texture on an offscreen D3D11 WARP target, black background, no world or sky dome.'}
   }
  }}}
 }
 Write-Host "Original star draw year=$year samples=$($samples.Count)"
}
$doc=[ordered]@{format='STARS24/1';assemblies=$hashes;scope='Unmodified original FillStarsBuffers and DrawStars completed on a real headless D3D11 WARP device. Actual uploaded vertex/index staging readback, real shader alpha/transform uniforms, draw-call gates, original air branch and depth/blend states. No patched game methods or CIL rewriting.';allocation_geometry_identical=$allocationVerified;vertices=$vertices;indices=$indices;samples=$samples.ToArray();native_captures=$captures}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();vertices=$vertices.Count;indices=$indices.Count;samples=$samples.Count;native_captures=$captures}) -Depth 12))
$target.Dispose();$starTexture.Dispose();$context.Dispose();$device2.Dispose();$native.Dispose()
