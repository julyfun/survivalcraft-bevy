[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/splash24'),[switch]$SetupOnly)
$splashSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -SetupOnly -OutputDirectory $OutputDirectory
Setup-Thermal @{name='open';boxes=,@(-4,64,-4,4,64,4,3);temperature=12;humidity=12;rain=0;season=0}
$identity=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null)
$camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_projectionMatrix' $identity;Set-Field $camera 'm_viewportMatrix' $identity
$player=New-Blank 'Game.ComponentPlayer';$pd=New-Blank 'Game.PlayerData';Set-Property $player 'PlayerData' $pd
$widget=New-Blank 'Game.GameWidget';Set-Field $pd 'm_gameWidget' $widget;Set-Property $camera 'GameWidget' $widget
$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/SplashOverlay',$texture))|Out-Null
$fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $exSub
# Reflection FieldInfo.SetValue eagerly initializes Sky's GPU-only static shaders.
# As in export_thermal_reference, inject dependencies with a field-store delegate;
# original Update/Draw methods and their bodies are never replaced.
$viewSky=New-Blank 'Game.SubsystemSky'
function Set-SkyField([string]$name,$value){
 $field=$viewSky.GetType().GetField($name,$flags);$method=[Reflection.Emit.DynamicMethod]::new('SetSkyFixture',[void],[type[]]@([object],[object]),[object].Module,$true)
 $il=$method.GetILGenerator();$il.Emit([Reflection.Emit.OpCodes]::Ldarg_0);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$viewSky.GetType());$il.Emit([Reflection.Emit.OpCodes]::Ldarg_1)
 if($field.FieldType.IsValueType){$il.Emit([Reflection.Emit.OpCodes]::Unbox_Any,$field.FieldType)}else{$il.Emit([Reflection.Emit.OpCodes]::Castclass,$field.FieldType)}
 $il.Emit([Reflection.Emit.OpCodes]::Stfld,$field);$il.Emit([Reflection.Emit.OpCodes]::Ret);$setter=$method.CreateDelegate([Action[object,object]]);$setter.Invoke($viewSky,$value)
}
Set-SkyField 'm_subsystemTerrain' $exSub;Set-SkyField 'm_subsystemFluidBlockBehavior' $fluid;Set-SkyField 'm_subsystemWeather' $weather
Set-SkyField 'm_drawOrders' ([int[]]@(-100,5,105));Set-SkyField 'FogEnabled' $true
Set-SkyField 'm_primitivesRenderer2d' ([Activator]::CreateInstance($engine.GetType('Engine.Graphics.PrimitivesRenderer2D')))
Set-Property $viewSky 'SkyLightIntensity' ([single]1)
function RGBA($c){return ,@([int]$c.R,[int]$c.G,[int]$c.B,[int]$c.A)}
function Capture-Batch($renderer){
 $vertices=@();foreach($batch in (Read-Field $renderer 'm_allBatches')){for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$vertices+=,[ordered]@{p=@($v.Position.X,$v.Position.Y,$v.Position.Z);uv=@($v.TexCoord.X,$v.TexCoord.Y);color=(RGBA $v.Color)}}};return ,$vertices
}
if($splashSetupOnly){return}
$cases=@()
foreach($name in @('dry','enter','exit','reentry','paused','turning','portrait')){
 $overlay=New-ObjectOf 'Game.ComponentScreenOverlays';Set-Field $overlay 'm_subsystemSky' $sky;Set-Field $overlay 'm_subsystemTime' $clock;Set-Field $overlay 'm_componentPlayer' $player
 $size=if($name-eq'portrait'){@(720,1180)}else{@(1180,720)};Set-Field $camera 'm_viewportSize' (Vec2 $size[0] $size[1])
 if($name-eq'exit'){Set-Field $clock 'm_gameTime' ([double]99);Set-Property $sky 'ViewUnderWaterDepth' ([single]1);$overlay.Update([single]0)}
 $frames=@()
 foreach($tick in 0..180){
  $time=100.+$tick/60.;if($name-eq'paused'){$time=100.+$(if($tick-lt30){$tick/60.}elseif($tick-lt90){0.5}else{($tick-60)/60.})}
  $depth=switch($name){'dry'{0};'exit'{-0.001};'reentry'{if(($tick-ge15-and$tick-lt24)-or($tick-ge30-and$tick-lt100)){0.001}else{0}};default{1}}
  $angle=if($name-eq'turning'){@([single](-3.1+0.035*$tick),[single](0.8*[Math]::Sin($tick/20.)),[single]0.3)}else{@([single]0,[single]0,[single]0)}
  $matrix=$engine.GetType('Engine.Matrix').GetMethod('CreateFromYawPitchRoll',$sf).Invoke($null,@($angle[0],$angle[1],$angle[2]));$forward=$matrix.Forward;$up=$matrix.Up
  Set-Field $camera 'm_viewDirection' $forward;Set-Field $camera 'm_viewUp' $up
  Set-Field $clock 'm_gameTime' ([double]$time);Set-Property $sky 'ViewUnderWaterDepth' ([single]$depth)
  $overlay.Update([single](1./60));$renderer=Read-Field $overlay 'm_primitivesRenderer2D';$renderer.Clear()
  $stopped=$false
  try{$overlay.Draw($camera,1101)}catch{if($_.Exception.ToString()-notmatch 'Flush'){throw};$stopped=$true}
  $frames+=,[ordered]@{time=$time;depth=[single]$depth;forward=@($forward.X,$forward.Y,$forward.Z);up=@($up.X,$up.Y,$up.Z);underwater=(Read-Field $overlay 'm_isUnderWater');cross_time=(Read-Field $overlay 'm_waterSurfaceCrossTime');vertices=(Capture-Batch $renderer);stopped_at_gpu_flush=$stopped}
 }
 $cases+=,[ordered]@{name=$name;size=$size;initial_underwater=($name-eq'exit');frames=$frames};Write-Host "Captured actual splash $name"
}
# Actual sky Draw establishes eye-depth before later lighting/device work.
# Only water/magma depth is claimed for samples whose air branch cannot finish.
$queries=@()
foreach($id in @(18,92,226,229,232,233)) {foreach($level in @(0,3,7,15)){
 foreach($y in 65..68){$exTerrain.SetCellValueFast(0,$y,0,($id-bor($level-shl14)))}
 foreach($eyeY in @(-0.001,0,64.999,65,65.001,67.9,68,68.1,68.87,68.87499,68.875,68.9,68.97499,68.975,68.999,69,255,256)){
  Set-Field $camera 'm_viewPosition' (Vec3 0.5 $eyeY 0.5)
  Set-Property $viewSky 'ViewUnderWaterDepth' ([single]::NaN);Set-Property $viewSky 'ViewUnderMagmaDepth' ([single]::NaN)
  try{$viewSky.Draw($camera,-100)}catch{}
  if([single]::IsNaN($viewSky.ViewUnderWaterDepth)-or[single]::IsNaN($viewSky.ViewUnderMagmaDepth)){throw 'Sky Draw did not reach camera-fluid calculation'}
  $queries+=,[ordered]@{id=$id;level=$level;eye=@([single]0.5,[single]$eyeY,[single]0.5);water=$viewSky.ViewUnderWaterDepth;magma=$viewSky.ViewUnderMagmaDepth}
 }
}}
$hashes['Textures/SplashOverlay.png']=(Get-FileHash (Join-Path $root 'assets/imported/Textures/SplashOverlay.png')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='SPLASH24/1';assemblies=$hashes;scope='Unmodified ComponentScreenOverlays.Update/Draw with controlled sky depth and game clock. Actual queued vertices/colors/UV before expected GPU Flush exception. Actual SubsystemSky.Draw eye depths; no fog/sky-color claim for aborted air branches. No original GPU image claim.';cases=$cases;queries=$queries}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;queries=$queries.Count}) -Depth 10))
