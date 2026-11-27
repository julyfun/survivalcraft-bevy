[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/fire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$cases=@()
foreach($data in 0..15){foreach($mode in 0..5){
 Setup-Fire
 $y=if($mode-eq5){255}else{65};$p=@(8,$y,8);$boxes=@();$value=104-bor($data-shl14)
 $exTerrain.SetCellValueFast(8,$y,8,$value)
 if($mode-eq1-or$mode-eq2){foreach($dy in 1..$mode){$v=104-bor($data-shl14);$exTerrain.SetCellValueFast(8,$y+$dy,8,$v);$boxes+=,@(8,($y+$dy),8,$v)}}
 if($mode-eq3-or$mode-eq4){for($f=0;$f-lt4;$f++){
  $d=$game.GetType('Game.CellFace').GetMethod('FaceToPoint3').Invoke($null,@([int]$f));$op=($f+2)%4
  $v=104-bor((1-shl$(if($mode-eq3){$op}else{$f}))-shl14)
  foreach($dy in 1..2){$exTerrain.SetCellValueFast(8+$d.X,$y+$dy,8+$d.Z,$v);$boxes+=,@((8+$d.X),($y+$dy),(8+$d.Z),$v)}
 }}
 $generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($exTerrain,$exSub,$null,$null,$null,$null))
 $geometry=New-ObjectOf 'Game.TerrainGeometry';$subsets=[Array]::CreateInstance($game.GetType('Game.TerrainGeometrySubset'),6)
 for($face=0;$face-lt6;$face++){$subsets[$face]=New-ObjectOf 'Game.TerrainGeometrySubset'}
 $geometry.AlphaTestSubsetsByFace=$subsets
 $blocks[104].GenerateTerrainVertices($generator,$geometry,$value,8,$y,8)
 $faces=@();for($face=0;$face-lt6;$face++){
  $s=$subsets[$face];if($s.Vertices.Count-eq0){continue};$vertices=@();$indices=@()
  for($j=0;$j-lt$s.Vertices.Count;$j++){$v=$s.Vertices.Array[$j];$vertices+=,@($v.X,$v.Y,$v.Z,$v.Tx,$v.Ty,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
  for($j=0;$j-lt$s.Indices.Count;$j++){$indices+=,[int]$s.Indices.Array[$j]}
  $faces+=,[ordered]@{face=$face;vertices=$vertices;indices=$indices}
 }
 $cases+=,[ordered]@{data=$data;mode=$mode;point=$p;neighbors=$boxes;faces=$faces}
}}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$file=Join-Path $OutputDirectory 'geometry.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='FIREGEOM24/1';assemblies=$hashes;slot=$blocks[104].DefaultTextureSlot;cases=$cases}) -Depth 20 -Compress))
$manifest=[ordered]@{format='FIREGEOM24/1';assemblies=$hashes;cases=$cases.Count;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'geometry-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
Write-Host "Exported $($cases.Count) original fire geometry cases"
