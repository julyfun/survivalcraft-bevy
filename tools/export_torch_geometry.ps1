[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/torch-geometry-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1'); Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1'); Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Torch')
$block=$blocks[31]; $block.Initialize()
$meshes=$block.GetType().GetField('m_blockMeshesByVariant',$flags).GetValue($block)
$variants=@()
for($data=0;$data -lt $meshes.Length;$data++) {
 $mesh=$meshes[$data]; $vertices=@(); $colors=@(); $uv=@(); $emissive=@()
 foreach($v in $mesh.Vertices) {
  $vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face)
  $uv+=,@($v.TextureCoordinates.X,$v.TextureCoordinates.Y)
  $colors+=,@([int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)
  $emissive+=,[bool]$v.IsEmissive
 }
 $boxes=@(); foreach($box in $block.GetCustomCollisionBoxes($null,(31 -bor ($data -shl 14)))) {
  $boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)
 }
 $faces=@(0..5|ForEach-Object{$block.IsFaceTransparent($null,[int]$_,(31 -bor ($data -shl 14)))})
 $variants+=,[ordered]@{boxes=$boxes;vertices=$vertices;painted_uv=$uv;indices=@($mesh.Indices);transparent_faces=$faces;colors=$colors;emissive=$emissive}
}
$shape=[ordered]@{id=31;kind='torch';full_block=31;full_paintable=$false;variants=$variants}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'shape.json'),(ConvertTo-Json -InputObject $shape -Depth 15 -Compress))
Write-Host "Executed original TorchBlock.Initialize: $($variants.Count) mounted meshes"
