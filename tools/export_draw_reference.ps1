# CPU capture of actual original DrawBlock queued triangles; never flushes a GPU batch.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/draw-reference'),[int]$Limit=0,[switch]$SetupOnly,[int[]]$Values,[switch]$WeaponEditorView)
$ErrorActionPreference='Stop'
$drawSetupOnly=$SetupOnly
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
foreach($name in @('SharpDX.dll','SharpDX.DXGI.dll','SharpDX.Direct3D11.dll','SharpDX.D3DCompiler.dll')) {
 $path=Join-Path $PackageDirectory $name;$destination=Join-Path $runtime $name
 if(!(Test-Path -LiteralPath $destination)){[IO.File]::WriteAllBytes($destination,[IO.File]::ReadAllBytes($path))}
 if((Get-FileHash $path).Hash-ne(Get-FileHash $destination).Hash){throw "Reference dependency hash mismatch: $name"}
 [Reflection.Assembly]::LoadFrom((Join-Path $runtime $name))|Out-Null;$hashes[$name]=(Get-FileHash $path).Hash.ToLowerInvariant()
}
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
$cacheType=$engine.GetType('Engine.Content.ContentCache');$setCache=$cacheType.GetMethod('Set')
$descriptions=$cacheType.GetField('m_contentDescriptionsByName',$sf).GetValue($null)
$imageType=$engine.GetType('Engine.Media.Image');$loadImage=$imageType.GetMethod('Load',$sf,$null,[type[]]@([IO.Stream]),$null)
$script:textures=[Collections.Generic.Dictionary[object,string]]::new([Collections.Generic.ReferenceEqualityComparer]::Instance)
foreach($file in (Get-ChildItem (Join-Path $root 'assets/imported') -Filter *.png -Recurse | Sort-Object FullName)) {
 $relative=[IO.Path]::GetRelativePath((Join-Path $root 'assets/imported'),$file.FullName).Replace('\','/')
 $name=$relative.Substring(0,$relative.Length-4)
 $stream=[IO.File]::OpenRead($file.FullName);try{$image=$loadImage.Invoke($null,@($stream))}finally{$stream.Dispose()}
 $texture=if($descriptions.ContainsKey($name)){Read-Field $descriptions[$name] 'Content'}else{$null};$cached=($null-ne$texture)
 if(!$texture -or !$engine.GetType('Engine.Graphics.Texture2D').IsInstanceOfType($texture)){$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))}
 Set-Property $texture 'Width' $image.Width;Set-Property $texture 'Height' $image.Height;$texture.Tag=$image
 if(!$cached){$setCache.Invoke($null,@($name,$texture))|Out-Null};$textures[$texture]=$relative
 $hashes[$relative]=(Get-FileHash $file.FullName).Hash.ToLowerInvariant()
 if($name-eq'Textures/Blocks'){$script:blockTexture=$texture}
}
$game.GetType('Game.BlocksTexturesManager').GetProperty('DefaultBlocksTexture',$sf).SetValue($null,$blockTexture)
$models=@(Get-ChildItem (Join-Path $root 'assets/imported/Models') -Filter *.bin | Sort-Object Name | ForEach-Object{$_.BaseName})
$modelsToLoad=@($models|Where-Object{!$descriptions.ContainsKey("Models/$_")})
Initialize-ReferenceShapes -ExtraModels $modelsToLoad -ExtraOnly
foreach($model in $models){$key="Models/$model.bin";$hashes[$key]=(Get-FileHash (Join-Path $root "assets/imported/$key")).Hash.ToLowerInvariant()}
$game.GetType('Game.BlocksManager').GetMethod('CalculateSlotTexCoordTables',$sf).Invoke($null,@())|Out-Null
$game.GetType('Game.LightingManager').GetMethod('Initialize').Invoke($null,@())|Out-Null
$failed=@();$initialized=0
foreach($b in $blocks|Select-Object -Unique){
 try{$b.Initialize();$initialized++}catch{$failed+=,[ordered]@{id=$b.BlockIndex;type=$b.GetType().Name;error=$_.Exception.GetBaseException().ToString()}}
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'initialization.json'),(ConvertTo-Json -InputObject ([ordered]@{initialized=$initialized;failed=$failed}) -Depth 10))
Write-Host "Initialized $initialized original block classes; failures $($failed.Count)"
if($drawSetupOnly){return}
$renderer=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.PrimitivesRenderer3D'))
$drawEnvironment=New-ObjectOf 'Game.DrawBlockEnvironmentData';$identity=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null);$white=$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)
$catalog=Get-Content (Join-Path $root 'src/data/creative24.json') -Raw|ConvertFrom-Json
$rows=@();$index=0
function Capture-Draw([int]$value,[string]$mode,$billboard,[single]$size=1,$modelMatrix=$identity) {
 $renderer.Clear();$drawEnvironment.DrawBlockMode=[Enum]::Parse($game.GetType('Game.DrawBlockMode'),$mode);$drawEnvironment.BillboardDirection=$billboard
 $b=$blocks[$value-band1023];$batchRows=@()
 $drawArgs=[object[]]@($renderer,$value,$white,$size,$modelMatrix,$drawEnvironment)
 try{$b.GetType().GetMethod('DrawBlock').Invoke($b,$drawArgs)|Out-Null}catch{throw "Draw $value $mode $($b.GetType().Name): $($_.Exception.GetBaseException().ToString())"}
 foreach($batch in $renderer.TexturedBatches){
  if($batch.TriangleVertices.Count-eq0){continue}
  $vertices=@();foreach($vertex in $batch.TriangleVertices){$p=$vertex.Position;$uv=$vertex.TexCoord;$c=$vertex.Color;$vertices+=,@($p.X,$p.Y,$p.Z,$uv.X,$uv.Y,[int]$c.R,[int]$c.G,[int]$c.B,[int]$c.A)}
  $batchRows+=,[ordered]@{texture=$textures[$batch.Texture];vertices=$vertices;indices=@($batch.TriangleIndices)}
 }
 return ,$batchRows
}
$entries=if($Values){@($Values|ForEach-Object{[pscustomobject]@{value=$_}})}else{$catalog.entries}
foreach($entry in $entries) {
 if($Limit-gt0-and$index-ge$Limit){break};$index++
 $v=[int]$entry.value;$b=$blocks[$v-band1023]
 $drawEnvironment.ViewProjectionMatrix=$null
 $ui=Capture-Draw $v 'UI' $null
 $matrixType=$engine.GetType('Engine.Matrix');$r=$b.FirstPersonRotation;$radian=[single]([single][Math]::PI/[single]180)
 $poseRotation=$matrixType.GetMethod('CreateFromYawPitchRoll').Invoke($null,@([single]($r.Y*$radian),[single]($r.X*$radian),[single]($r.Z*$radian)))
 $poseTranslation=$matrixType.GetMethod('CreateTranslation',$sf,$null,[type[]]@($v3),$null).Invoke($null,@($b.FirstPersonOffset))
 $first=Capture-Draw $v 'FirstPerson' $null $b.FirstPersonScale ($poseRotation*$poseTranslation)
 $third=Capture-Draw $v 'ThirdPerson' $null
 $world=Capture-Draw $v 'World' (Vec3 0 0 -1) ([single]0.3)
 $turned=Capture-Draw $v 'World' (Vec3 1 0 0) ([single]0.3)
 $billboard=(ConvertTo-Json -InputObject $world -Depth 20 -Compress)-ne(ConvertTo-Json -InputObject $turned -Depth 20 -Compress)
 $drawEnvironment.DrawBlockMode=[Enum]::Parse($game.GetType('Game.DrawBlockMode'),'UI');$drawEnvironment.BillboardDirection=$null
 $view=$b.GetIconViewOffset($v,$drawEnvironment);$offset=$b.GetIconBlockOffset($v,$drawEnvironment);$rotation=$b.FirstPersonRotation;$fpOffset=$b.FirstPersonOffset
 $iconScale=$b.GetIconViewScale($v,$drawEnvironment)
 $matrixType=$engine.GetType('Engine.Matrix')
 $look=$matrixType.GetMethod('CreateLookAt').Invoke($null,@($view,(Vec3 0 0 0),(Vec3 0 1 0)))
 if($WeaponEditorView){
  $look=switch($v-band1023){
   191 {$matrixType.GetMethod('CreateLookAt').Invoke($null,@((Vec3 -1 .2 .6),(Vec3 0 .2 0),(Vec3 0 1 0)))}
   200 {$matrixType.GetMethod('CreateLookAt').Invoke($null,@((Vec3 0 1 .2),(Vec3 0 0 .2),(Vec3 0 0 -1)))}
   212 {$matrixType.GetMethod('CreateLookAt').Invoke($null,@((Vec3 1 0 0),(Vec3 0 0 0),(Vec3 0 0 -1)))}
   default {throw 'Unsupported weapon editor value'}
  }
 }
 $projection=$matrixType.GetMethod('CreateOrthographic').Invoke($null,@([single]3.6,[single]3.6,[single]-11,[single]9))
 $clip=$matrixType.GetMethod('CreateScale',$sf,$null,[type[]]@([single],[single],[single]),$null).Invoke($null,@([single]2,[single]2,[single]1))
 $drawEnvironment.ViewProjectionMatrix=$look*$projection*$clip
 $modelMatrix=$matrixType.GetMethod('CreateTranslation',$sf,$null,[type[]]@($v3),$null).Invoke($null,@($offset))
 if($WeaponEditorView){$modelMatrix=$identity}
 $projected=Capture-Draw $v 'UI' $null $iconScale $modelMatrix
 $drawEnvironment.ViewProjectionMatrix=$null
 $rows+=,[ordered]@{value=$v;ui=$ui;first=$first;third=$third;world=$world;world_turned=$turned;projected=$projected;billboard=$billboard;icon_view=@($view.X,$view.Y,$view.Z);icon_offset=@($offset.X,$offset.Y,$offset.Z);icon_scale=$iconScale;first_person_scale=$b.FirstPersonScale;first_person_rotation=@($rotation.X,$rotation.Y,$rotation.Z);first_person_offset=@($fpOffset.X,$fpOffset.Y,$fpOffset.Z)}
 Write-Host "Captured $index value ${v} in all four drawing modes"
}
$doc=[ordered]@{format='DB24/2';assemblies=$hashes;scope='Actual unmodified DrawBlock: UI unit and actual BlockIconWidget view/projection; resting FirstPerson uses original scale/rotation/offset; ThirdPerson unit; World uses original pickable size 0.3 and billboard -Z/+X. White global color, default environment/light. CPU texture pixels and source-tagged models; batches captured before GPU Flush.';draws=$rows}
if($WeaponEditorView){$doc.scope+=' Projected capture uses the three original weapon widget CustomViewMatrix values and identity model offset, as BlockIconWidget.Draw requires.'}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'draws.json'),(ConvertTo-Json -InputObject $doc -Depth 40 -Compress))
