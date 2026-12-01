[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/wire-geometry-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1'); Initialize-ReferenceExplosions
Setup-Footsteps 42 $false
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
$game.GetType('Game.LightingManager').GetMethod('CalculateLightingTables',$sf).Invoke($null,@())|Out-Null
$circuit=New-ObjectOf 'Game.SubsystemElectricity'
Set-Property $circuit 'SubsystemTerrain' $exSub
$generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($exTerrain,$exSub,$circuit,$null,$null,$null))
$normals=@(@(0,0,1),@(1,0,0),@(0,0,-1),@(-1,0,0),@(0,1,0),@(0,-1,0))
$cases=@()
foreach($mount in 0..5) {
 $tangent=@(0..5 | Where-Object {$_ -ne $mount -and $_ -ne @(2,3,0,1,5,4)[$mount]})
 foreach($kind in @('isolated','straight','elbow','tee','cross','switch','soil')) {
  for($x=5;$x -le 11;$x++){for($z=5;$z -le 11;$z++){for($y=62;$y -le 68;$y++){$exTerrain.SetCellValueFast($x,$y,$z,(15 -shl 10))}}}
  $value=133 -bor ((1 -shl $mount) -shl 14)
  $cells=@();$cells+=,@(8,65,8,$value)
  $opposite=@(2,3,0,1,5,4)[$tangent[0]]
  $perpendicular=@($tangent | Where-Object {$_ -ne $tangent[0] -and $_ -ne $opposite})[0]
  $dirs=switch($kind){'straight'{@($tangent[0],$opposite)}'elbow'{@($tangent[0],$perpendicular)}'tee'{@($tangent[0],$perpendicular,$opposite)}'cross'{$tangent}'switch'{@($tangent[0])}default{@()}}
  foreach($dir in $dirs) {
   $n=$normals[$dir];$other=if($kind -eq 'switch'){141 -bor (($mount -shl 1) -shl 14)}else{$value}
   $cells+=,@((8+$n[0]),(65+$n[1]),(8+$n[2]),$other)
  }
  $n=$normals[$mount];$support=if($kind -eq 'soil'){2}else{3}
  $cells+=,@((8-$n[0]),(65-$n[1]),(8-$n[2]),$support)
  foreach($c in $cells){$exTerrain.SetCellValueFast([int]$c[0],[int]$c[1],[int]$c[2],([int]$c[3] -bor (15 -shl 10)))}
  $subset=New-ObjectOf 'Game.TerrainGeometrySubset'
  $geometry=New-ObjectOf 'Game.TerrainGeometry';$geometry.SubsetOpaque=$subset
  $blocks[133].GenerateTerrainVertices($generator,$geometry,($value -bor (15 -shl 10)),8,65,8)
  $vertices=@();foreach($v in $subset.Vertices){$vertices+=,@($v.X,$v.Y,$v.Z,$v.Tx,$v.Ty,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
  $cases+=,[ordered]@{mount=$mount;kind=$kind;cells=$cells;vertices=$vertices;indices=@($subset.Indices)}
  $subset.Dispose()
 }
}
$centers=@()
$zero2=[Activator]::CreateInstance($engine.GetType('Engine.Vector2'),@([single]0,[single]0))
foreach($id in @(140,137,143,156,134,135,145,224,184,146,180,181)) {
 $width=[single](Read-Field $blocks[$id] 'm_centerBoxSize')
 $centers+=,[ordered]@{id=$id;size=$width}
 foreach($mount in 0..5) {
  for($x=5;$x -le 11;$x++){for($z=5;$z -le 11;$z++){for($y=62;$y -le 68;$y++){$exTerrain.SetCellValueFast($x,$y,$z,(15 -shl 10))}}}
  $value=$id -bor (($mount -shl 2) -shl 14)
  $cells=@();$cells+=,@(8,65,8,$value)
  foreach($face in 0..5) {
   if($face -eq $mount -or $face -eq @(2,3,0,1,5,4)[$mount]){continue}
   $n=$normals[$face];$cells+=,@((8+$n[0]),(65+$n[1]),(8+$n[2]),(133 -bor ((1 -shl $mount) -shl 14)))
  }
  $n=$normals[$mount];$cells+=,@((8-$n[0]),(65-$n[1]),(8-$n[2]),3)
  foreach($c in $cells){$exTerrain.SetCellValueFast([int]$c[0],[int]$c[1],[int]$c[2],([int]$c[3] -bor (15 -shl 10)))}
  $subset=New-ObjectOf 'Game.TerrainGeometrySubset'
  # The unmodified mounted block calls this method after its shaded body mesh.
  # Capture only its connecting wires, independent of the already-exported body.
  $generator.GenerateWireVertices(($value -bor (15 -shl 10)),8,65,8,$mount,$width,$zero2,$subset)
  $vertices=@();foreach($v in $subset.Vertices){$vertices+=,@($v.X,$v.Y,$v.Z,$v.Tx,$v.Ty,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
  $cases+=,[ordered]@{mount=$mount;kind='mounted-device';center_size=$width;cells=$cells;vertices=$vertices;indices=@($subset.Indices)}
  $subset.Dispose()
 }
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject ([ordered]@{format='WIRETERRAIN24/2';assemblies=$hashes;centers=$centers;cases=$cases}) -Depth 15 -Compress))
Write-Host "Executed $($cases.Count) original wire terrain cases"
