[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/vital-stats-layout'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$fonts=@();$texts=@();
foreach($size in @('18u')){
 $font=$fontMap[$size];$glyphs=@();foreach($code in 32..126){$g=$font.GetGlyph([char]$code);$glyphs+=,[ordered]@{code=[string][char]$code;uv1=@($g.TexCoord1.X,$g.TexCoord1.Y);uv2=@($g.TexCoord2.X,$g.TexCoord2.Y);offset=@($g.Offset.X,$g.Offset.Y);width=$g.Width;blank=$g.IsBlank}}
 $fonts+=,[ordered]@{size=18;underlined=$true;width=$font.Texture.Width;height=$font.Texture.Height;glyph_height=$font.GlyphHeight;spacing=@($font.Spacing.X,$font.Spacing.Y);scale=$font.Scale;glyphs=$glyphs}
 foreach($text in @('Health','Body Heat','Experience','Insulation')) {foreach($scale in 0.7,1.,1.25){foreach($anchor in 3,9){
  $batch=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.FontBatch2D'));$batch.Font=$font;$batch.QueueText([string]$text,(Vec2 81.25 21.75),[single]0,$white,([Enum]::ToObject($engine.GetType('Engine.Graphics.TextAnchor'),$anchor)),(Vec2 $scale $scale),(Vec2 0 0),[single]0)
  $vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.TexCoord.X,$v.TexCoord.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
  $measure=$font.MeasureText($text,(Vec2 $scale $scale),(Vec2 0 0))
  $texts+=,[ordered]@{font=18;underlined=$true;text=[string]$text;scale=[single]$scale;anchor=$anchor;origin=@(81.25,21.75);measure=@($measure.X,$measure.Y);vertices=$vertices;indices=@($batch.TriangleIndices)}
 }}}
}


$stream=[IO.File]::OpenRead((Join-Path $root 'tests/fixtures/vital-stats24/reference.json.gz'));$gzip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionMode]::Decompress);$reader=[IO.StreamReader]::new($gzip)
try{$frozen=$reader.ReadToEnd()|ConvertFrom-Json}finally{$reader.Dispose();$gzip.Dispose();$stream.Dispose()}
$wraps=@();$paragraphs=@($frozen.topics|ForEach-Object{$_.text});$paragraphs+=@('This-is-a-test with punctuation; brackets (hello), slash/a/b and +symbols=too.',"  whitespace  `n`nlongwordwithoutanybreakatall  ")
foreach($width in 1,80,200,540,640){foreach($text in $paragraphs){
 $label=New-ObjectOf 'Game.LabelWidget';$label.Font=$fontMap[18];$label.Text=$text;$label.WordWrap=$true;$label.Size=Vec2 $width -1
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($label,@((Vec2 $width ([single]::PositiveInfinity))))|Out-Null
 $lines=@();foreach($line in (Read-Field $label 'm_lines')){$lines += [string]$line}
 $wraps+=,[ordered]@{width=$width;text=$text;lines=$lines;desired=@($label.DesiredSize.X,$label.DesiredSize.Y)}
}}
$doc=[ordered]@{format='VITAL-STATS-LAYOUT24/1';assemblies=$hashes;scope='Actual original FontReader, GetGlyph, FontBatch2D.QueueText, MeasureText and LabelWidget.Measure using offscreen D3D11 WARP; queues only, no original framebuffer.';fonts=$fonts;texts=$texts;bevels=@();wraps=$wraps}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();fonts=$fonts.Count;text_cases=$texts.Count;wrap_cases=$wraps.Count}) -Depth 8))
$device2.Dispose();$native.Dispose()
