# Dot-source after loading the original assemblies/BlocksData and reflection helpers.
# Recreate Model.Initialize's CPU data only. Original Block.Initialize and BlockMesh
# methods execute unchanged; GPU allocation is unnecessary for source-tagged buffers.
function Initialize-ReferenceShapes {
 param([string[]]$ExtraModels=@(),[switch]$ExtraOnly)
 $names=if($ExtraOnly){$ExtraModels}else{@('Slab','Stairs')+$ExtraModels}
 foreach($name in $names) {
  $stream=[IO.File]::OpenRead((Join-Path $root "assets/imported/Models/$name.bin"))
  try {
   $null=$stream.ReadByte() # ModelContentReader's keepSourceVertexDataInTags flag.
   $md=$engine.GetType('Engine.Content.ModelDataContentReader').GetMethod('ReadModelData').Invoke($null,@($stream))
  } finally {$stream.Dispose()}
  $model=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.Model'))
  $vbs=@();$ibs=@()
  foreach($buffer in $md.Buffers) {
   $vb=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.VertexBuffer'))
   Set-Property $vb 'VertexDeclaration' $buffer.VertexDeclaration
   Set-Property $vb 'VerticesCount' ([int]($buffer.Vertices.Length/$buffer.VertexDeclaration.VertexStride))
   $vb.Tag=$buffer.Vertices;$vbs+=,$vb
   $ib=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.IndexBuffer'))
   Set-Property $ib 'IndicesCount' ([int]($buffer.Indices.Length/2))
   $ib.Tag=$buffer.Indices;$ibs+=,$ib
  }
  foreach($bone in $md.Bones) {
   $parent=if($bone.ParentBoneIndex -ge 0){$model.Bones[$bone.ParentBoneIndex]}else{$null}
   $null=$model.NewBone($bone.Name,$bone.Transform,$parent)
  }
  foreach($mesh in $md.Meshes) {
   $mm=$model.NewMesh($mesh.Name,$model.Bones[$mesh.ParentBoneIndex],$mesh.BoundingBox)
   $model.GetType().GetField('m_meshes',$flags).GetValue($model).Add($mm)
   foreach($part in $mesh.MeshParts) {
    $null=$mm.NewMeshPart($vbs[$part.BuffersDataIndex],$ibs[$part.BuffersDataIndex],$part.StartIndex,$part.IndicesCount,$part.BoundingBox)
   }
  }
  $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Models/$name",$model))|Out-Null
 }
 if($ExtraOnly){return}
 $slab=$game.GetType('Game.SlabBlock');$stairs=$game.GetType('Game.StairsBlock')
 foreach($b in $blocks) {
  if($slab.IsInstanceOfType($b) -or $stairs.IsInstanceOfType($b)) {$b.Initialize()}
 }
}
function Export-ReferenceShapes([string]$destination) {
 $output=@()
 $placements=@()
 $miner=New-Blank 'Game.ComponentMiner';$creature=New-Blank 'Game.ComponentCreature';$human=New-Blank 'Game.ComponentHumanModel'
 Set-Property $miner 'ComponentCreature' $creature;Set-Property $creature 'ComponentCreatureModel' $human
 foreach($b in $blocks) {
  $type=$b.GetType();$slab=$game.GetType('Game.SlabBlock').IsInstanceOfType($b)
  if(!$slab -and !$game.GetType('Game.StairsBlock').IsInstanceOfType($b)){continue}
  $baseType=$type.BaseType
  $meshes=$baseType.GetField('m_uncoloredBlockMeshes',$flags).GetValue($b)
  $colored=$baseType.GetField('m_coloredBlockMeshes',$flags).GetValue($b)
  $variants=@()
  for($data=0;$data -lt $meshes.Length;$data++) {
   $mesh=$meshes[$data];$vertices=@();$painted=@()
   for($i=0;$i -lt $mesh.Vertices.Count;$i++) {
    $v=$mesh.Vertices[$i];$c=$colored[$data].Vertices[$i]
    $vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face)
    $painted+=,@($c.TextureCoordinates.X,$c.TextureCoordinates.Y)
   }
   $boxes=@();foreach($box in $b.GetCustomCollisionBoxes($null,($b.BlockIndex -bor ($data -shl 14)))) {
    $boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)
   }
   $faces=@();for($f=0;$f -lt 6;$f++){$faces+=,$b.IsFaceTransparent($null,$f,($b.BlockIndex -bor ($data -shl 14)))}
   $rays=@()
   for($face=0;$face -lt 6;$face++){foreach($u in @([single]0.25,[single]0.75)){foreach($v in @([single]0.25,[single]0.75)){
    $positions=@(@($u,$v,2),@(2,$u,$v),@($u,$v,-1),@(-1,$u,$v),@($u,2,$v),@($u,-1,$v))
    $directions=@(@(0,0,-1),@(-1,0,0),@(0,0,1),@(1,0,0),@(0,-1,0),@(0,1,0))
    $p=$positions[$face];$d=$directions[$face]
    $ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 $p[0] $p[1] $p[2]),(Vec3 $d[0] $d[1] $d[2])))
    $args=[object[]]@($ray,$null,($b.BlockIndex -bor ($data -shl 14)),$true,0,[Activator]::CreateInstance($engine.GetType('Engine.BoundingBox')))
    $distance=$b.GetType().GetMethod('Raycast').Invoke($b,$args)
    $rays+=,[ordered]@{start=$p;direction=$d;distance=$distance}
   }}}
   $variants+=,[ordered]@{data=$data;boxes=$boxes;vertices=$vertices;painted_uv=$painted;indices=@($mesh.Indices);transparent_faces=$faces;rays=$rays}
  }
  $full=if($slab){$baseType.GetField('m_fullBlockIndex',$flags).GetValue($b)}else{0}
  foreach($itemData in $(if($slab){@(0,1,2,62,63)}else{@(0,4,16,32,992)})) {
   foreach($targetData in @(-1,0,1)) {for($face=0;$face -lt 6;$face++){foreach($height in @([single]0.25,[single]0.5,[single]0.75)){
    foreach($angle in $(if($slab){@(0)}else{@(0,0.7,1.57079632679,3.14159265359,4.71238898038)})) {
     $q=$engine.GetType('Engine.Quaternion').GetMethod('CreateFromAxisAngle').Invoke($null,@((Vec3 0 1 0),[single]$angle))
     Set-Field $human 'm_eyeRotation' $q
     $forward=$engine.GetType('Engine.Matrix').GetMethod('CreateFromQuaternion').Invoke($null,@($q)).Forward
     $item=$b.BlockIndex -bor ($itemData -shl 14)
     $target=if($targetData -lt 0){3}else{$b.BlockIndex -bor ($targetData -shl 14)}
     $hit=New-ObjectOf 'Game.TerrainRaycastResult';$hit.Value=$target
     $hit.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]0,[int]0,[int]0,[int]$face))
     $hit.Ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 0 $height 0),(Vec3 0 0 1)))
     $hit.Distance=[single]0
     $placed=$b.GetPlacementValue($null,$miner,$item,$hit)
     $merge=$placed.CellFace.X -ne 0 -or $placed.CellFace.Y -ne 0 -or $placed.CellFace.Z -ne 0
     $placements+=,[ordered]@{item=$item;target=$target;face=$face;height=$height;forward=@($forward.X,$forward.Y,$forward.Z);value=$placed.Value;merge=$merge}
    }
   }}}
  }
  $output+=,[ordered]@{id=$b.BlockIndex;name=$type.Name;kind=$(if($slab){'slab'}else{'stairs'});full_block=$full;full_paintable=$game.GetType('Game.IPaintableBlock').IsInstanceOfType($blocks[$full]);variants=$variants}
 }
 $models=[ordered]@{};foreach($name in @('Slab','Stairs')){$models[$name]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root "assets/imported/Models/$name.bin")))).ToLowerInvariant()}
 $palette=@();foreach($c in $game.GetType('Game.WorldPalette').GetField('DefaultColors',$sf).GetValue($null)){$palette+=,@([int]$c.R,[int]$c.G,[int]$c.B)}
 # Exhaust the original corner transition for all front/back variants. Empty behavior
 # callbacks isolate this one subsystem; ChangeCell and terrain downgrade still execute.
 $terrain=New-ObjectOf 'Game.Terrain';$null=$terrain.AllocateChunk(0,0)
 $sub=New-ObjectOf 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 $updater=New-Blank 'Game.TerrainUpdater';Set-Field $updater 'm_terrain' $terrain;Set-Property $sub 'TerrainUpdater' $updater
 $behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$behaviorType=$game.GetType('Game.SubsystemBlockBehavior')
 $empty=[Array]::CreateInstance($behaviorType,0);$all=[Array]::CreateInstance($behaviorType.MakeArrayType(),1024)
 for($i=0;$i -lt 1024;$i++){$all[$i]=$empty};Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $sub 'm_subsystemBlockBehaviors' $behaviors
 $stairsBehavior=New-ObjectOf 'Game.SubsystemStairsBlockBehavior';Set-Property $stairsBehavior 'SubsystemTerrain' $sub
 $corners=[Collections.Generic.List[byte]]::new()
 for($d=0;$d -lt 24;$d++) {
  $direction=$game.GetType('Game.StairsBlock').GetMethod('RotationToDirection').Invoke($null,@([int]($d -band 3)))
  for($front=0;$front -le 24;$front++){for($back=0;$back -le 24;$back++) {
   $value=49 -bor ($d -shl 14);$terrain.SetCellValueFast(8,70,8,$value)
   $fv=if($front -eq 24){0}else{49 -bor ($front -shl 14)};$bv=if($back -eq 24){0}else{49 -bor ($back -shl 14)}
   $terrain.SetCellValueFast((8+$direction.X),70,(8+$direction.Z),$fv)
   $terrain.SetCellValueFast((8-$direction.X),70,(8-$direction.Z),$bv)
   $stairsBehavior.OnBlockAdded($value,0,8,70,8)
   $corners.Add([byte]($terrain.GetCellValue(8,70,8) -shr 14))
  }}
 }
 $document=[ordered]@{format='S24/1';version='2.4.40.8';assembly_sha256=$hashes['Survivalcraft.exe'];model_sha256=$models;palette=$palette;scope='Unmodified Initialize, BlockMesh, GetCustomCollisionBoxes, IsFaceTransparent, Raycast, GetPlacementValue and stair corner behavior; original model bytes in CPU-only source-tagged buffers';placements=$placements;corners=$corners.ToArray();blocks=$output}
 [IO.File]::WriteAllText($destination,(ConvertTo-Json -InputObject $document -Depth 32 -Compress))
 Write-Host "Exported original shapes for $($output.Count) block types"
}
