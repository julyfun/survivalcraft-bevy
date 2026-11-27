[CmdletBinding()]
param([string]$PackageDirectory)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory (Join-Path $PSScriptRoot '../target/crafting-ui-reference') -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1')
Initialize-ReferenceItems
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
function Point([string]$s){return ,@($s.Split(',')|ForEach-Object{[single]$_.Trim()})}
$views=@()
foreach($name in @('FullInventoryWidget','CraftingTableWidget','FurnaceWidget')) {
 $path=Join-Path $root "assets/imported/Widgets/$name.xml";$hashes["Widgets/$name.xml"]=(Get-FileHash $path).Hash.ToLowerInvariant()
 [xml]$xml=[IO.File]::ReadAllText($path);$nodes=$xml.DocumentElement.ChildNodes
 $furnace=$name-eq'FurnaceWidget'
 $grid=$nodes|Where-Object{$_.GetAttribute('Name')-eq$(if($furnace){'FurnaceGrid'}else{'CraftingGrid'})}
 $inventory=$nodes|Where-Object{$_.GetAttribute('Name')-eq'InventoryGrid'}
 $result=$nodes|Where-Object{$_.GetAttribute('Name')-eq$(if($furnace){'ResultSlot'}else{'CraftingResultSlot'})}
 $remains=$nodes|Where-Object{$_.GetAttribute('Name')-eq$(if($furnace){'RemainsSlot'}else{'CraftingRemainsSlot'})}
 $background=$nodes|Where-Object{$_.LocalName-eq'BevelledRectangleWidget'}
 $arrowNode=$nodes|Where-Object{$_.LocalName-eq'ArrowLineWidget'}
 $title=$nodes|Where-Object{$_.LocalName-eq'LabelWidget'}|Select-Object -First 1
 $vertices=@()
 foreach($a in $arrowNode){
  $arrow=New-ObjectOf 'Game.ArrowLineWidget';$arrow.Width=[single]$a.Width;$arrow.ArrowWidth=[single]$a.ArrowWidth;$arrow.AbsoluteCoordinates=$true;$arrow.PointsString=$a.PointsString
  $arrow.GetType().GetMethod('ParsePoints',$flags).Invoke($arrow,@())|Out-Null
  foreach($v in (Read-Field $arrow 'm_vertices')){$vertices+=,@($v.X,$v.Y)}
 }
 $views+=,[ordered]@{size=$(if($furnace){4}else{[int]$grid.ColumnsCount});panel=(Point $background.Size);slot=@(72,72);grid=(Point $grid.GetAttribute('CanvasWidget.Position'));inventory=(Point $inventory.GetAttribute('CanvasWidget.Position'));result=(Point $result.GetAttribute('CanvasWidget.Position'));remains=(Point $remains.GetAttribute('CanvasWidget.Position'));title=[string]$title.Text;title_position=(Point $title.GetAttribute('CanvasWidget.Position'));arrow_vertices=$vertices;arrow_color=@(0,0,0,96)}
}
$data=[ordered]@{format='CU24/1';assemblies=$hashes;scope='Packaged inventory XML coordinates and actual original ArrowLineWidget.ParsePoints triangles. 72-unit slot size from InventorySlotWidget constructor. Other widget styling/font/rendering is separate.';views=$views}
[IO.File]::WriteAllText((Join-Path $root 'src/data/crafting-ui24.json'),(ConvertTo-Json -InputObject $data -Depth 20 -Compress))
Write-Host "Exported original personal/workbench/furnace UI coordinates and arrow triangles"
