[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/inventory-panel-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$panels=@()
foreach($name in @('FullInventoryWidget','CraftingTableWidget','FurnaceWidget','ChestWidget','ClothingWidget','CreativeInventoryWidget')){
 $path=Join-Path $root "assets/imported/Widgets/$name.xml"
 $document=[System.Xml.Linq.XElement]::Load($path)
 $node=$document.Elements()|Where-Object{$_.Name.LocalName-eq'BevelledRectangleWidget'}|Select-Object -First 1
 if(!$node){throw "No background in $name"}
 # Execute original XML conversion and setters. Do not read a missing hashtable
 # .clear key: PowerShell resolves that spelling to Hashtable.Clear().
 $widget=New-ObjectOf 'Game.BevelledRectangleWidget'
 $widget.LoadContents($null,$node)
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($widget,@((Vec2 614 382)))|Out-Null
 $game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($widget,@((Vec2 0 0),(Vec2 614 382)))|Out-Null
 $dc=New-ObjectOf 'Game.Widget+DrawContext';$widget.Draw($dc)
 $batch=Read-Field $widget 'm_flatBatch';$vertices=@()
 foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
 $panels+=,[ordered]@{widget=$name;xml_sha256=(Get-FileHash $path).Hash.ToLowerInvariant();xml=$node.ToString();size=@([int]$widget.ActualSize.X,[int]$widget.ActualSize.Y);center_color=@([int]$widget.CenterColor.R,[int]$widget.CenterColor.G,[int]$widget.CenterColor.B,[int]$widget.CenterColor.A);bevel=$widget.BevelSize;directional=$widget.DirectionalLight;vertices=$vertices;indices=@($batch.TriangleIndices)}
}
$shape=[ordered]@{name='inventory-panel';size=$panels[0].size;vertices=$panels[0].vertices;indices=$panels[0].indices}
$doc=[ordered]@{format='INVENTORY-PANEL24/1';assemblies=$hashes;scope='Six actual packaged XML background nodes loaded by original Widget.LoadContents, Measure, Arrange and BevelledRectangleWidget.Draw. Original draw queues only; no whole-screen or GPU framebuffer parity claim. Historical transparent-center exporter bug is not rerun.';panels=$panels}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 16 -Compress))
$bytes=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();panels=$panels.Count;vertices=($panels|ForEach-Object{$_.vertices.Count}|Measure-Object -Sum).Sum}) -Depth 8))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'shapes.json'),(ConvertTo-Json -InputObject @($shape) -Depth 14 -Compress))
$device2.Dispose();$native.Dispose()
