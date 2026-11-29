[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/electric-shapes-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1');Initialize-ReferenceExplosions
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes -ExtraOnly -ExtraModels @('Wire','Battery','Lightbulbs','Switch','Button')
foreach($id in @(133,138,139,141,142)){$blocks[$id].Initialize()}
$output=@();$boxCount=0;$vertexCount=0
foreach($id in @(133,138,139,141,142)){
 $block=$blocks[$id];$variants=@()
 $dataValues=switch($id){133{0..63}138{@(0)}139{@(0..5)+@(0..5|ForEach-Object{$_-bor(15-shl3)})}141{@(0..11|ForEach-Object{(($_%6)-shl1)-bor[int][Math]::Floor($_/6)})}142{0..5}}
 foreach($data in $dataValues){
  $value=[int]($id-bor($data-shl14));$boxes=@()
  foreach($box in $block.GetCustomCollisionBoxes($exSub,$value)){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z);$boxCount++}
  $meshes=switch($id){
   133{@()}
   138{@(Read-Field $block 'm_blockMesh')}
   139{@((Read-Field $block 'm_sidesBlockMeshes')[$data-band7],(Read-Field $block $(if(($data-shr3)-band15){'m_bulbBlockMeshesLit'}else{'m_bulbBlockMeshes'}))[$data-band7])}
   141{$index=[int]$block.GetType().GetMethod('CalculateIndex',$flags).Invoke($block,@($value));@((Read-Field $block 'm_blockMeshesByIndex')[$index])}
   142{@((Read-Field $block 'm_blockMeshesByFace')[$data])}
  }
  $vertices=@();$indices=@()
  foreach($mesh in $meshes){
   $start=$vertices.Count
   foreach($vertex in $mesh.Vertices){$vertices+=,@($vertex.Position.X,$vertex.Position.Y,$vertex.Position.Z,$vertex.TextureCoordinates.X,$vertex.TextureCoordinates.Y,[int]$vertex.Face);$vertexCount++}
   foreach($i in $mesh.Indices){$indices+=([int]$i+$start)}
  }
  $rays=@()
  foreach($face in 0..5){foreach($u in @([single]0.25,[single]0.75)){foreach($v in @([single]0.25,[single]0.75)){
   $p=@(@($u,$v,2),@(2,$u,$v),@($u,$v,-1),@(-1,$u,$v),@($u,2,$v),@($u,-1,$v))[$face]
   $d=@(@(0,0,-1),@(-1,0,0),@(0,0,1),@(1,0,0),@(0,-1,0),@(0,1,0))[$face]
   $ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 $p[0] $p[1] $p[2]),(Vec3 $d[0] $d[1] $d[2])))
   $arguments=[object[]]@($ray,$null,$value,$true,0,[Activator]::CreateInstance($engine.GetType('Engine.BoundingBox')))
   $distance=$block.GetType().GetMethod('Raycast').Invoke($block,$arguments)
   $rays+=,[ordered]@{start=$p;direction=$d;distance=$distance;box_index=$arguments[4]}
  }}}
  $variants+=,[ordered]@{data=$data;boxes=$boxes;vertices=$vertices;indices=$indices;rays=$rays}
 }
 $output+=,[ordered]@{id=$id;kind=$block.GetType().Name;variants=$variants}
}
$fence=$game.GetType('Game.FenceBlock',$true)
if($fence.MetadataToken-ne0x02000123){throw 'Mounted support exception type differs from inspected CIL'}
$fences=@(0..1023|Where-Object{$fence.IsInstanceOfType($blocks[$_])})
$null=$exTerrain.AllocateChunk(0,0)
$placements=@();$digs=@()
foreach($id in @(133,138,139,141,142)){foreach($data in @(0,1,7,15,63,255,2047)){foreach($old in @(0,133,(133-bor(16-shl14)),(133-bor(63-shl14)),3,(3-bor(31-shl14)))){foreach($face in 0..5){
 $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]8,[int]65,[int]8,[int]$face))
 $n=$game.GetType('Game.CellFace').GetMethod('FaceToPoint3',$sf).Invoke($null,@([int]$face))
 $exTerrain.SetCellValueFast((8+$n.X),(65+$n.Y),(8+$n.Z),$old)
 $item=[int]($id-bor($data-shl14));$placed=$blocks[$id].GetPlacementValue($exSub,$null,$item,$hit)
 $placements+=,[ordered]@{item=$item;adjacent=$old;face=$face;value=$placed.Value}
}}}}
foreach($mask in 0..63){foreach($color in @(0,(64-bor(3-shl7)))){foreach($index in 0..5){
 $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.CollisionBoxIndex=$index
 $value=[int](133-bor(($mask-bor$color)-shl14));$dug=$blocks[133].GetDigValue($exSub,$null,$value,0,$hit)
 $digs+=,[ordered]@{value=$value;box_index=$index;next=$dug.Value}
}}}
foreach($model in @('Wire','Battery','Lightbulbs','Switch','Button')){$hashes['Models/'+$model+'.bin']=(Get-FileHash (Join-Path $root "assets/imported/Models/$model.bin")).Hash.ToLowerInvariant()}
$supports=@(0..1023|ForEach-Object{[ordered]@{id=$_;collidable=$blocks[$_].IsCollidable;transparent=$blocks[$_].IsTransparent}})
$doc=[ordered]@{format='ELECTRIC-SHAPES24/1';assemblies=$hashes;scope='Original Block.Initialize, collision boxes/raycast indices, GetPlacementValue/GetDigValue and support fields, plus original CPU world meshes for battery/bulb/switch/button. Wire world rendering is a separate adaptation; no GPU/framebuffer claims.';fence_support_ids=$fences;blocks=$output;placements=$placements;digs=$digs;support_properties=$supports}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();blocks=$output.Count;variants=($output|ForEach-Object{$_.variants.Count}|Measure-Object -Sum).Sum;boxes=$boxCount;vertices=$vertexCount;fence_support_ids=$fences;placement_queries=$placements.Count;dig_queries=$digs.Count;ray_queries=24*95}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10));$manifest|ConvertTo-Json
