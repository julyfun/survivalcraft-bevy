[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/pumpkin-terrain-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1');Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Pumpkins')
Setup-Footsteps 42 $false
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
$game.GetType('Game.LightingManager').GetMethod('CalculateLightingTables',$sf).Invoke($null,@())|Out-Null
for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){for($y=63;$y-le68;$y++){$exTerrain.SetCellValueFast($x,$y,$z,(15-shl10))}}}
$generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($exTerrain,$exSub,$null,$null,$null,$null))
$cases=@()
foreach($id in @(131,244)){
 $block=$blocks[$id];$block.Initialize()
 foreach($data in 0..15){
  $value=$id-bor($data-shl14);$exTerrain.SetCellValueFast(8,65,8,($value-bor(15-shl10)))
  $geometry=New-ObjectOf 'Game.TerrainGeometry';$opaque=New-ObjectOf 'Game.TerrainGeometrySubset';$alpha=New-ObjectOf 'Game.TerrainGeometrySubset'
  $geometry.SubsetOpaque=$opaque;$geometry.SubsetAlphaTest=$alpha
  $block.GenerateTerrainVertices($generator,$geometry,($value-bor(15-shl10)),8,65,8)
  $sets=@()
  foreach($subset in @($opaque,$alpha)){
   $vertices=@();for($i=0;$i-lt$subset.Vertices.Count;$i++){$v=$subset.Vertices.Array[$i];$vertices+=,@($v.X,$v.Y,$v.Z,$v.Tx,$v.Ty,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
   $indices=@();for($i=0;$i-lt$subset.Indices.Count;$i++){$indices+=,[int]$subset.Indices.Array[$i]}
   $sets+=,[ordered]@{vertices=$vertices;indices=$indices};$subset.Dispose()
  }
  $cases+=,[ordered]@{value=$value;id=$id;data=$data;opaque=$sets[0];alpha=$sets[1]}
 }
}
$doc=[ordered]@{format='PUMPKINTERRAIN24/1';assemblies=$hashes;scope='Unmodified BasePumpkinBlock.Initialize and GenerateTerrainVertices at [8,65,8], brightness .5 and cell light 15. Both opaque mesh and alpha-test plant output, alive/dead and all sizes. No source GPU claim.';cases=$cases}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json $doc -Depth 20 -Compress))
Write-Host "Executed $($cases.Count) original pumpkin terrain cases"
