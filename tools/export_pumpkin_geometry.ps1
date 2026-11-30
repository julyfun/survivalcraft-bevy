[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/pumpkin-reference-v1'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1');Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Pumpkins')
$output=@()
foreach($id in @(131,244)) {
 $block=$blocks[$id];$block.Initialize()
 $type=$game.GetType('Game.BasePumpkinBlock');$meshes=$type.GetField('m_blockMeshesBySize',$flags).GetValue($block)
 $variants=@()
 for($data=0;$data-lt 8;$data++) {
  $size=$type.GetMethod('GetSize',$sf).Invoke($null,@([int]$data));$mesh=$meshes[$size]
  $vertices=@();$colors=@();$uv=@()
  foreach($v in $mesh.Vertices){
   $vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face)
   $uv+=,@($v.TextureCoordinates.X,$v.TextureCoordinates.Y);$colors+=,@($v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)
  }
  $value=$id-bor($data-shl 14);$boxes=@()
  foreach($box in $block.GetCustomCollisionBoxes($null,$value)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)}
  $faces=@(0..5|ForEach-Object{$block.IsFaceTransparent($null,[int]$_,$value)})
  $variants+=,[ordered]@{boxes=$boxes;vertices=$vertices;painted_uv=$uv;indices=@($mesh.Indices);transparent_faces=$faces;colors=$colors}
 }
 $output+=,[ordered]@{id=$id;kind='pumpkin';full_block=$id;full_paintable=$false;variants=$variants}
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'shapes.json'),(ConvertTo-Json -InputObject $output -Depth 15 -Compress))
Write-Output "Exported $($output.Count) pumpkin blocks with 8 growth stages each."
