[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/overlays24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -SetupOnly -OutputDirectory $OutputDirectory
Setup-Thermal @{name='open';boxes=,@(-4,64,-4,4,64,4,3);temperature=12;humidity=12;rain=0;season=0}
$overlay=New-ObjectOf 'Game.ComponentScreenOverlays';Set-Field $overlay 'm_subsystemTerrain' $exSub
$camera=New-Blank 'Game.FppCamera'
$identity=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null)
Set-Field $camera 'm_projectionMatrix' $identity;Set-Field $camera 'm_viewportMatrix' $identity
$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/IceOverlay',$texture))|Out-Null
function Draw-UntilFlush($name,$arguments){
 try{$overlay.GetType().GetMethod($name,$flags).Invoke($overlay,$arguments)|Out-Null;throw 'Expected CPU-only flush to stop'}
 catch{ $e=$_.Exception.GetBaseException();if($_.Exception.ToString()-notmatch 'Flush'){throw};return $e.GetType().FullName }
}
function RGBA($c){return ,@([int]$c.R,[int]$c.G,[int]$c.B,[int]$c.A)}
$ice=@();$blackout=@();$sizes=@(@(1180,720),@(800,600),@(720,1180),@(2560,1080),@(1000,1000),@(840,672),@(80,720),@(720,1180),@(1180,720))
foreach($size in $sizes){foreach($factor in @(0,0.01,0.05,0.25,0.5,0.8,1)){
 Set-Field $camera 'm_viewportSize' (Vec2 $size[0] $size[1]);Set-Field $overlay 'm_light' ([single]$(if($factor-eq0.25){0.35}else{1}))
 $renderer=Read-Field $overlay 'm_primitivesRenderer3D';$renderer.Clear()
 $exception=Draw-UntilFlush 'DrawIceOverlay' @($camera,[single]$factor)
 $grid=@();foreach($v in (Read-Field $overlay 'm_iceVertices')){$grid+=,@($v.X,$v.Y)}
 $vertices=@();$indices=@();foreach($batch in (Read-Field $renderer 'm_allBatches')){
  for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$vertices+=,[ordered]@{p=@($v.Position.X,$v.Position.Y,$v.Position.Z);uv=@($v.TexCoord.X,$v.TexCoord.Y);color=(RGBA $v.Color)}}
  for($i=0;$i-lt$batch.TriangleIndices.Count;$i++){$indices+=,[int]$batch.TriangleIndices.Array[$i]}
 }
 $point=Read-Field $overlay 'm_cellsCount'
 $ice+=,[ordered]@{size=$size;factor=[single]$factor;light=(Read-Field $overlay 'm_light');cells=@($point.X,$point.Y);grid=$grid;vertices=$vertices;indices=$indices;random=(Read-Field $overlay 'm_random').State;stopped_at_gpu_flush=$exception}
};Write-Host "Captured original ice $($size[0]) x $($size[1])"}
$black=$engine.GetType('Engine.Color').GetField('Black',$sf).GetValue($null)
foreach($factor in @(0,0.01,0.010001,0.1,0.25,0.5,0.5001,0.75,0.9,1)){
 $renderer=Read-Field $overlay 'm_primitivesRenderer2D';$renderer.Clear();Set-Field $camera 'm_viewportSize' (Vec2 1180 720)
 $inner=[single][Math]::Clamp([single]([single]2*([single]$factor-[single]0.5)),[single]0,[single]1)
 $exception=Draw-UntilFlush 'DrawOverlay' @($camera,$black,$inner,[single]$factor)
 $vertices=@();foreach($batch in (Read-Field $renderer 'm_allBatches')){for($i=0;$i-lt$batch.TriangleVertices.Count;$i++){$v=$batch.TriangleVertices.Array[$i];$vertices+=,[ordered]@{p=@($v.Position.X,$v.Position.Y,$v.Position.Z);color=(RGBA $v.Color)}}}
 $blackout+=,[ordered]@{factor=[single]$factor;inner=$inner;vertices=$vertices;stopped_at_gpu_flush=$exception}
}
$hashes['Textures/IceOverlay.png']=(Get-FileHash (Join-Path $root 'assets/imported/Textures/IceOverlay.png')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='OVERLAYS24/1';assemblies=$hashes;scope='Actual unmodified DrawIceOverlay and DrawOverlay on desktop camera. Capture queued vertices/indices before expected CPU-only GPU flush exception; no original GPU image claim. Identity projection fixes geometry scale; cached light is controlled. Repeated viewport sizes exercise resize and cached grid.';ice=$ice;blackout=$blackout}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();ice_cases=$ice.Count;blackout_cases=$blackout.Count;ice_vertices=($ice|ForEach-Object{$_.vertices.Count}|Measure-Object -Sum).Sum}) -Depth 10))
