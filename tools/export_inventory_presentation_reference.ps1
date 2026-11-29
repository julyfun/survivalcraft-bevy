[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/inventory-presentation-current'))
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
foreach($size in 12,24){
 $font=$fontMap[$size];$glyphs=@();foreach($code in 32..126){$g=$font.GetGlyph([char]$code);$glyphs+=,[ordered]@{code=[string][char]$code;uv1=@($g.TexCoord1.X,$g.TexCoord1.Y);uv2=@($g.TexCoord2.X,$g.TexCoord2.Y);offset=@($g.Offset.X,$g.Offset.Y);width=$g.Width;blank=$g.IsBlank}}
 $fonts+=,[ordered]@{size=$size;width=$font.Texture.Width;height=$font.Texture.Height;glyph_height=$font.GlyphHeight;spacing=@($font.Spacing.X,$font.Spacing.Y);scale=$font.Scale;glyphs=$glyphs}
 foreach($text in @('Inventory','Handcrafting','Crafting','Furnace','Batch','Fuel','Split','...','1','64','1024','Wooden Axe','A V',"a`nb", "a`rb", "a$([char]0x200b)b", "a$([char]0xa0)b")) {foreach($scale in 0.5,1.,1.25){foreach($anchor in 0,1,2,3,4,8,16){
  $batch=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.FontBatch2D'));$batch.Font=$font;$batch.QueueText([string]$text,(Vec2 81.25 21.75),[single]0,$white,([Enum]::ToObject($engine.GetType('Engine.Graphics.TextAnchor'),$anchor)),(Vec2 $scale $scale),(Vec2 0 0),[single]0)
  $vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.TexCoord.X,$v.TexCoord.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
  $measure=$font.MeasureText($text,(Vec2 $scale $scale),(Vec2 0 0))
  $texts+=,[ordered]@{font=$size;text=[string]$text;scale=[single]$scale;anchor=$anchor;origin=@(81.25,21.75);measure=@($measure.X,$measure.Y);vertices=$vertices;indices=@($batch.TriangleIndices)}
 }}}
}
$bevels=@()
foreach($case in @(@{name='panel';size=@(614,382);bevel=3;directional=.4},@{name='slot';size=@(72,72);bevel=-2;directional=.15;clear=$true},@{name='hot-slot';size=@(46,46);bevel=-2;directional=.15;clear=$true},@{name='fuel-grate';size=@(24,44);bevel=-2;directional=.4;clear=$true})){
 $widget=New-ObjectOf 'Game.BevelledRectangleWidget';$widget.Size=Vec2 $case.size[0] $case.size[1];$widget.BevelSize=[single]$case.bevel;$widget.DirectionalLight=[single]$case.directional
 if($case.ContainsKey('clear') -and $case['clear']){$widget.CenterColor=Color4 0 0 0 0}
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($widget,@((Vec2 $case.size[0] $case.size[1])))|Out-Null;$game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($widget,@((Vec2 0 0),(Vec2 $case.size[0] $case.size[1])))|Out-Null
 $dc=New-ObjectOf 'Game.Widget+DrawContext';$widget.Draw($dc);$batch=Read-Field $widget 'm_flatBatch';$vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
 $bevels+=,[ordered]@{name=$case.name;size=$case.size;bevel=[single]$case.bevel;directional=[single]$case.directional;vertices=$vertices;indices=@($batch.TriangleIndices)}
 Write-Host "Executed original bevel draw $($case.name)"
}

$batch=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.FlatBatch2D'))
foreach($r in @(@(80.,96),@(79.5,64),@(80.5,48))){$batch.QueueEllipse((Vec2 80 80),(Vec2 $r[0] $r[0]),[single]0,(Color4 0 0 0 $r[1]),64)}
$batch.QueueDisc((Vec2 80 80),(Vec2 80 80),[single]0,(Color4 0 0 0 48),64)
$vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
$lines=@();foreach($v in $batch.LineVertices){$lines+=,@($v.Position.X,$v.Position.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
$bevels+=,[ordered]@{name='drag-target';size=@(160,160);bevel=0.;directional=0.;vertices=$vertices;indices=@($batch.TriangleIndices);line_vertices=$lines;line_indices=@($batch.LineIndices)}
Write-Host 'Executed original drag target ellipse/disc queues'
$doc=[ordered]@{format='INVENTORY-PRESENTATION24/1';assemblies=$hashes;scope='Actual unmodified fonts/FontBatch2D.QueueText/MeasureText and BevelledRectangleWidget.Measure/Arrange/Draw with default original rounded BevelledShapeRenderer. Offscreen D3D11 WARP loads original font textures. Draw queues, not original full framebuffer. Fixed labels/scales/anchors and original panel/slot sizes.';fonts=$fonts;texts=$texts;bevels=$bevels}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();fonts=$fonts.Count;text_cases=$texts.Count;bevels=$bevels.Count}) -Depth 8))
# Historical fixtures/assets are immutable. Review new exports before importing.
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'shapes.json'),(ConvertTo-Json -InputObject $bevels -Depth 14 -Compress))
$device2.Dispose();$native.Dispose()
