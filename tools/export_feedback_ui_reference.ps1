[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/feedback-ui-reference-v1'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
function Snapshot-Bar($bar){
 [ordered]@{count=$bar.BarsCount;size=@($bar.BarSize.X,$bar.BarSize.Y);spacing=$bar.Spacing;layout=[string]$bar.LayoutDirection;flip=$bar.FlipDirection;blending=$bar.BarBlending;half=$bar.HalfBars;lit=@($bar.LitBarColor.R,$bar.LitBarColor.G,$bar.LitBarColor.B,$bar.LitBarColor.A);unlit=@($bar.UnlitBarColor.R,$bar.UnlitBarColor.G,$bar.UnlitBarColor.B,$bar.UnlitBarColor.A);margin=@($bar.Margin.X,$bar.Margin.Y);horizontal=[string]$bar.HorizontalAlignment;vertical=[string]$bar.VerticalAlignment}
}
$slot=New-ObjectOf 'Game.InventorySlotWidget'
$fields=@();$type=$slot.GetType();while($type){$fields+=@($type.GetFields($flags)|Where-Object{$_.Name-match'health|durab'}|ForEach-Object{[ordered]@{name=$_.Name;type=$_.FieldType.FullName}});$type=$type.BaseType}
$field=$slot.GetType().GetFields($flags)|Where-Object{$_.FieldType.Name-eq'ValueBarWidget'}|Select-Object -First 1
$bar=$field.GetValue($slot)
$record=Snapshot-Bar $bar
$bar.IsVisible=$true
$game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($slot,@((Vec2 72 72)))|Out-Null
$game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($slot,@((Vec2 0 0),(Vec2 72 72)))|Out-Null
$record.actual=@($bar.ActualSize.X,$bar.ActualSize.Y);$record.transform=@($bar.GlobalTransform.M41,$bar.GlobalTransform.M42)
Write-Host (ConvertTo-Json -InputObject $record -Depth 5 -Compress)
$bar.IsVisible=$true;$game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($bar,@((Vec2 12 36)))|Out-Null
$game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($bar,@((Vec2 0 0),(Vec2 12 36)))|Out-Null
$barDraws=@()
foreach($value in @(0,(1./6),.5,(5./6),1)){
 $bar.Value=[single]$value;$dc=New-ObjectOf 'Game.Widget+DrawContext';$bar.Draw($dc);$vertices=@()
 foreach($batch in $dc.PrimitivesRenderer2D.TexturedBatches){foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.TexCoord.X,$v.TexCoord.Y,$v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)}}
 $barDraws+=,[ordered]@{value=$value;vertices=$vertices}
}
$loading=New-ObjectOf 'Game.ValueBarWidget';$xml=[System.Xml.Linq.XElement]::Load((Join-Path $root 'assets/imported/Screens/GameLoadingScreen.xml'));$node=$xml.Descendants()|Where-Object{$_.Name.LocalName-eq'ValueBarWidget'}|Select-Object -First 1;$loading.LoadContents($null,$node)
$feedbackShapes=@()
foreach($spec in @(@('pause-info',528,80,'DialogArea'),@('pause-button',160,60,''))){
 $widget=New-ObjectOf $(if($spec[3]){'Game.BevelledRectangleWidget'}else{'Game.BevelledButtonWidget'})
 if(!$spec[3]){$widget.Update()}
 if($spec[3]){$widget.LoadContents($null,[System.Xml.Linq.XElement]::Load((Join-Path $root "assets/imported/Styles/$($spec[3]).xml")))}
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($widget,@((Vec2 $spec[1] $spec[2])))|Out-Null
 $game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($widget,@((Vec2 0 0),(Vec2 $spec[1] $spec[2])))|Out-Null
 if(!$spec[3]){$widget=$widget.Children.Find('BevelledButton.Rectangle',$null,$true)}
 $dc=New-ObjectOf 'Game.Widget+DrawContext';$widget.Draw($dc)
 $batch=Read-Field $widget 'm_flatBatch';$vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)}
 $feedbackShapes+=,[ordered]@{name=$spec[0];size=@($spec[1],$spec[2]);vertices=$vertices;indices=@($batch.TriangleIndices)}
}
$result=[ordered]@{format='FEEDBACK-UI24/1';assemblies=$hashes;durability=$record;durability_draws=$barDraws;loading=(Snapshot-Bar $loading);fields=$fields;shapes=$feedbackShapes}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 20 -Compress))
$device2.Dispose();$native.Dispose()
Write-Output (ConvertTo-Json -InputObject $record -Depth 5)
