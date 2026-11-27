[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/thermal24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Thermal @{boxes=@()}
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
$game.GetType('Game.LightingManager').GetMethod('CalculateLightingTables',$sf).Invoke($null,@())|Out-Null
# Explicit full light, no wire subsystem: measure the gauge itself, using the real
# GenerateTerrainVertices/mesh transforms and original quantized atlas coordinates.
for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){for($y=63;$y-le68;$y++){$exTerrain.SetCellValueFast($x,$y,$z,(15-shl10))}}}
$generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($exTerrain,$exSub,$null,$null,$meters,$null))
$cases=@();$block=$blocks[120];$point=P3 @(8,65,8)
foreach($data in 0..3){foreach($reading in 0..20){
 $value=120-bor($data-shl14);$exTerrain.SetCellValueFast(8,65,8,($value-bor(15-shl10)))
 (Read-Field $meters 'm_thermometersByPoint')[$point]=[int]$reading
 $geometry=New-ObjectOf 'Game.TerrainGeometry';$subset=New-ObjectOf 'Game.TerrainGeometrySubset';$geometry.SubsetOpaque=$subset
 $block.GenerateTerrainVertices($generator,$geometry,$value,8,65,8)
 $vertices=@();for($i=0;$i-lt$subset.Vertices.Count;$i++){$v=$subset.Vertices.Array[$i];$vertices+=,@($v.X,$v.Y,$v.Z,$v.Tx,$v.Ty,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
 $indices=@();for($i=0;$i-lt$subset.Indices.Count;$i++){$indices+=,[int]$subset.Indices.Array[$i]}
 $boxes=@();foreach($b in $block.GetCustomCollisionBoxes($exSub,$value)){$boxes+=,@($b.Min.X,$b.Min.Y,$b.Min.Z,$b.Max.X,$b.Max.Y,$b.Max.Z)}
 $cases+=,[ordered]@{data=$data;reading=$reading;boxes=$boxes;vertices=$vertices;indices=$indices};$subset.Dispose()
}}
$placements=@();foreach($face in 0..5){$hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]8,[int]65,[int]8,[int]$face));$p=$block.GetPlacementValue($exSub,$null,120,$hit);$placements+=,[ordered]@{face=$face;value=$p.Value}}
foreach($asset in @('Models/Thermometer.bin','Textures/Blocks.png')){$hashes[$asset]=(Get-FileHash (Join-Path $root "assets/imported/$asset")).Hash.ToLowerInvariant()}
$doc=[ordered]@{format='THERMOMETER24/1';assemblies=$hashes;scope='Unmodified ThermometerBlock.Initialize/GetCustomCollisionBoxes/GetPlacementValue/GenerateTerrainVertices at (8,65,8), light 15. No electricity subsystem: wires excluded.';cases=$cases;placements=$placements}
$file=Join-Path $OutputDirectory 'geometry.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'geometry-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;placements=$placements.Count}) -Depth 10))
$runtime=Join-Path $root 'src/data/thermometer24.json.gz';if(!(Test-Path $runtime)-or(Get-FileHash $runtime).Hash-ne(Get-FileHash ($file+'.gz')).Hash){[IO.File]::WriteAllBytes($runtime,[IO.File]::ReadAllBytes($file+'.gz'))}
Write-Host "Exported $($cases.Count) original thermometer gauge meshes and six placement faces"
