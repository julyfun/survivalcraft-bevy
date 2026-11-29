[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/sleep-font-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
# A real offscreen D3D11 WARP device loads the unchanged original font and shader.
$dx=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.dll'));$dx11=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.Direct3D11.dll'))
$deviceType=$dx11.GetType('SharpDX.Direct3D11.Device');$driver=$dx.GetType('SharpDX.Direct3D.DriverType');if(!$driver){$driver=$dx11.GetType('SharpDX.Direct3D.DriverType')}
$native=$deviceType.GetConstructor([type[]]@($driver)).Invoke(@([Enum]::Parse($driver,'Warp')))
$query=$deviceType.GetMethods()|Where-Object{$_.Name-eq'QueryInterface'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq0}|Select-Object -First 1
$device2=$query.MakeGenericMethod($dx11.GetType('SharpDX.Direct3D11.Device2')).Invoke($native,@());$wrapper=$engine.GetType('Engine.Graphics.Wrapper');$wrapper.GetField('Device',$sf).SetValue($null,$device2);$wrapper.GetField('Context',$sf).SetValue($null,$device2.ImmediateContext2)

function Vec2([single]$x,[single]$y){return [Activator]::CreateInstance($engine.GetType('Engine.Vector2'),@($x,$y))}
function Color4([int]$r,[int]$g,[int]$b,[int]$a){return [Activator]::CreateInstance($engine.GetType('Engine.Color'),@($r,$g,$b,$a))}
$white=Color4 255 255 255 255
$fontMap=@{}
foreach($size in 12,18,24,32){
 $stream=[IO.File]::OpenRead((Join-Path $root "assets/imported/Fonts/Pericles$size.bin"))
 try{$font=$engine.GetType('Engine.Content.BitmapFontContentReader').GetMethod('ReadBitmapFont').Invoke($null,@($stream))}finally{$stream.Dispose()}
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Fonts/Pericles$size",$font))|Out-Null;$fontMap[$size]=$font
}
$engine.GetType('Engine.Media.BitmapFont').GetField('m_debugFont',$sf).SetValue($null,$fontMap[24])
$fonts=@();$texts=@();
foreach($size in 18,32){
 $font=$fontMap[$size];$glyphs=@();foreach($code in 32..126){$g=$font.GetGlyph([char]$code);$glyphs+=,[ordered]@{code=[string][char]$code;uv1=@($g.TexCoord1.X,$g.TexCoord1.Y);uv2=@($g.TexCoord2.X,$g.TexCoord2.Y);offset=@($g.Offset.X,$g.Offset.Y);width=$g.Width;blank=$g.IsBlank}}
 $fonts+=,[ordered]@{size=$size;width=$font.Texture.Width;height=$font.Texture.Height;glyph_height=$font.GlyphHeight;spacing=@($font.Spacing.X,$font.Spacing.Y);scale=$font.Scale;glyphs=$glyphs}
 foreach($text in @('Zzz...','Aaa...','Tap to wake up early','You fell unconscious from lack of sleep')) {foreach($scale in 0.7,1.,1.25){foreach($anchor in 3,9){
  $batch=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.FontBatch2D'));$batch.Font=$font;$batch.QueueText([string]$text,(Vec2 81.25 21.75),[single]0,$white,([Enum]::ToObject($engine.GetType('Engine.Graphics.TextAnchor'),$anchor)),(Vec2 $scale $scale),(Vec2 0 0),[single]0)
  $vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.TexCoord.X,$v.TexCoord.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
  $measure=$font.MeasureText($text,(Vec2 $scale $scale),(Vec2 0 0))
  $texts+=,[ordered]@{font=$size;text=[string]$text;scale=[single]$scale;anchor=$anchor;origin=@(81.25,21.75);measure=@($measure.X,$measure.Y);vertices=$vertices;indices=@($batch.TriangleIndices)}
 }}}
}

$doc=[ordered]@{format='SLEEP-FONT24/1';assemblies=$hashes;scope='Actual original FontReader, GetGlyph, FontBatch2D.QueueText and MeasureText using offscreen D3D11 WARP. Draw queues only, not full original framebuffer.';fonts=$fonts;texts=$texts;bevels=@()}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();fonts=$fonts.Count;text_cases=$texts.Count}) -Depth 8))
$device2.Dispose();$native.Dispose()
