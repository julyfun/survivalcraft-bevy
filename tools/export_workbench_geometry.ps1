[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/workbench-geometry-reference-v1'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1');Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('CraftingTable')
$block=$blocks[27];$block.Initialize()
$mesh=$block.GetType().GetField('m_blockMesh',$flags).GetValue($block)
$vertices=@();$colors=@();$uv=@()
foreach($v in $mesh.Vertices){
 $vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face)
 $uv+=,@($v.TextureCoordinates.X,$v.TextureCoordinates.Y)
 $colors+=,@($v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)
}
$boxes=@();foreach($box in $block.GetCustomCollisionBoxes($null,27)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)}
$faces=@(0..5|ForEach-Object{$block.IsFaceTransparent($null,[int]$_,27)})
$shape=[ordered]@{id=27;kind='workbench';full_block=27;full_paintable=$false;variants=@([ordered]@{boxes=$boxes;vertices=$vertices;painted_uv=$uv;indices=@($mesh.Indices);transparent_faces=$faces;colors=$colors})}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'shape.json'),(ConvertTo-Json -InputObject $shape -Depth 15 -Compress))
[ordered]@{source_sha256=$hashes['Survivalcraft.exe'];vertices=$vertices.Count;indices=$mesh.Indices.Count;boxes=$boxes;transparent_faces=$faces;colors=@($colors|ForEach-Object{$_-join','}|Sort-Object -Unique)} | ConvertTo-Json -Depth 8
