[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/terrain-feedback-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_draw_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
function New-Arena {
 $script:terrain=New-ObjectOf 'Game.Terrain'
 for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$null=$terrain.AllocateChunk($x,$z)}}
 $script:sub=New-ObjectOf 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 $updater=New-Blank 'Game.TerrainUpdater';Set-Field $updater 'm_terrain' $terrain;Set-Property $sub 'TerrainUpdater' $updater
 $behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$empty=[Array]::CreateInstance($bt,0);$script:all=[Array]::CreateInstance($bt.MakeArrayType(),1024)
 for($i=0;$i-lt1024;$i++){$all[$i]=$empty};Set-Field $behaviors 'm_blockBehaviorsByContents' $all;Set-Field $sub 'm_subsystemBlockBehaviors' $behaviors
 Set-Field $sub 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $script:pickables=New-ObjectOf 'Game.SubsystemPickables';Set-Field $pickables 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo');Set-Field $sub 'm_subsystemPickables' $pickables
 $script:clock=New-Blank 'Game.SubsystemTime';$audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $clock
 $script:fire=New-ObjectOf 'Game.SubsystemFireBlockBehavior';Set-Property $fire 'SubsystemTerrain' $sub;Set-Field $fire 'm_subsystemTime' $clock
 $script:water=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';$script:magma=New-ObjectOf 'Game.SubsystemMagmaBlockBehavior'
 foreach($b in @($water,$magma)){Set-Property $b 'SubsystemTerrain' $sub;Set-Property $b 'SubsystemTime' $clock;Set-Property $b 'SubsystemAudio' $audio;Set-Property $b 'SubsystemAmbientSounds' (New-Blank 'Game.SubsystemAmbientSounds')}
 Set-Field $magma 'm_subsystemFireBlockBehavior' $fire;Set-Field $magma 'm_subsystemParticles' (New-ObjectOf 'Game.SubsystemParticles')
 $cactus=New-ObjectOf 'Game.SubsystemCactusBlockBehavior';Set-Property $cactus 'SubsystemTerrain' $sub
 $ivy=New-ObjectOf 'Game.SubsystemIvyBlockBehavior';Set-Property $ivy 'SubsystemTerrain' $sub
 foreach($pair in @(@(18,$water),@(92,$magma),@(127,$cactus),@(197,$ivy),@(104,$fire))){$one=[Array]::CreateInstance($bt,1);$one[0]=$pair[1];$all[[int]$pair[0]]=$one}
}
function Set-Cells($cells){foreach($p in $cells){$terrain.SetCellValueFast([int]$p[0],[int]$p[1],[int]$p[2],[int]$p[3])}}
function Snapshot-Cells {
 $cells=@();for($x=-4;$x-le20;$x++){for($z=-4;$z-le20;$z++){for($y=62;$y-le71;$y++){$v=$terrain.GetCellValue($x,$y,$z);if($v-band1023){$cells+=,@($x,$y,$z,($v-band(-bnot0x3c00)))}}}}
 return ,$cells
}
function Capture-Mesh($cells) {
 $generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($terrain,$sub,$null,$null,$null,$null))
 $vertices=@();$indices=@()
 foreach($p in $cells){
  $geo=New-ObjectOf 'Game.TerrainGeometry';$sets=@()
  foreach($kind in @('Opaque','AlphaTest','Transparent')){
   $set=New-ObjectOf 'Game.TerrainGeometrySubset';$geo."Subset$kind"=$set;$sets+=,$set
   $faces=[Array]::CreateInstance($game.GetType('Game.TerrainGeometrySubset'),6)
   for($f=0;$f-lt6;$f++){$faces[$f]=New-ObjectOf 'Game.TerrainGeometrySubset';$sets+=,$faces[$f]};$geo."${kind}SubsetsByFace"=$faces
  }
  $blocks[$p[3]-band1023].GenerateTerrainVertices($generator,$geo,[int]$p[3],[int]$p[0],[int]$p[1],[int]$p[2])
  foreach($set in $sets){
   $offset=$vertices.Count
   for($i=0;$i-lt$set.Vertices.Count;$i++){$v=$set.Vertices.Array[$i];$vertices+=,@($v.X,$v.Y,$v.Z,$v.Tx,$v.Ty)}
   for($i=0;$i-lt$set.Indices.Count;$i++){$indices+=,($offset+[int]$set.Indices.Array[$i])}
   $set.Dispose()
  }
 }
 return [ordered]@{vertices=$vertices;indices=$indices}
}
$meshCases=@();$flows=@()
foreach($id in @(18,92)){foreach($axis in 0..3){
 New-Arena
 $cells=@();for($x=4;$x-le12;$x++){for($z=4;$z-le12;$z++){$cells+=,@($x,63,$z,3);if($(switch($axis){0{$x-le8}1{$z-le8}2{$x-ge8}3{$z-ge8}})){$cells+=,@($x,64,$z,3)}}}
 Set-Cells $cells;$sub.ChangeCell(8,65,8,$id);$sub.ProcessModifiedCells()
 foreach($stage in 0..1){
  if($stage){$t=if($id-eq18){.25}else{2.};Set-Field $clock 'm_gameTime' ([double]$t);Set-Field $clock 'm_gameTimeDelta' ([single](1./30.));$water.Update([single](1./30.));$magma.Update([single](1./30.));$sub.ProcessModifiedCells()}
  $cells=Snapshot-Cells;$name="$id-step-$axis-$stage"
  $meshCases+=,[ordered]@{name=$name;cells=$cells;mesh=(Capture-Mesh $cells)}
  if($stage){$flows+=,[ordered]@{name=$name;id=$id;axis=$axis;cells=$cells}}
 }
}}
foreach($data in @(0,15,16)) {
 New-Arena;$cells=@(@(8,65,8,13),@(9,65,8,(13-bor($data-shl14))));Set-Cells $cells
 $meshCases+=,[ordered]@{name="birch-neighbor-$data";cells=$cells;mesh=(Capture-Mesh $cells)}
}
New-Arena
$cactus=$blocks[127];$mesh=Read-Field $cactus 'm_blockMesh';$vertices=@();$colors=@();$uv=@()
foreach($v in $mesh.Vertices){$vertices+=,@($v.Position.X,$v.Position.Y,$v.Position.Z,$v.TextureCoordinates.X,$v.TextureCoordinates.Y,[int]$v.Face);$uv+=,@($v.TextureCoordinates.X,$v.TextureCoordinates.Y);$colors+=,@($v.Color.R,$v.Color.G,$v.Color.B,$v.Color.A)}
$boxes=@();foreach($b in $cactus.GetCustomCollisionBoxes($sub,127)){$boxes+=,@($b.Min.X,$b.Min.Y,$b.Min.Z,$b.Max.X,$b.Max.Y,$b.Max.Z)}
$shape=[ordered]@{id=127;kind='cactus';full_block=127;full_paintable=$false;variants=@([ordered]@{boxes=$boxes;vertices=$vertices;painted_uv=$uv;indices=@($mesh.Indices);transparent_faces=@(0..5|ForEach-Object{$cactus.IsFaceTransparent($sub,[int]$_,127)});colors=$colors})}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'cactus-shape.json'),(ConvertTo-Json $shape -Depth 15 -Compress))
$leaf=@();$env=New-ObjectOf 'Game.DrawBlockEnvironmentData'
foreach($id in @(12,13,14,225,256,263)){foreach($data in 0..31){foreach($t in @(0,8,15)){foreach($h in @(0,15)){
 $v=$id-bor($data-shl14);$env.Temperature=$t;$env.Humidity=$h;$c=$blocks[$id].GetLeavesItemColor($v,$env)
 $leaf+=,@($v,$t,$h,$blocks[$id].GetFaceTextureSlot(4,$v),[int]$c.R,[int]$c.G,[int]$c.B)
}}}}
$support=@()
foreach($kind in @('cactus-base','cactus-middle','ivy-wall','ivy-chain','ivy-opposite-above','magma-tree')){
 New-Arena;$cells=@();$action=@(8,64,8,0)
 switch($kind){
  'cactus-base' {$cells=@(@(8,64,8,7),@(8,65,8,127),@(8,66,8,127),@(8,67,8,127))}
  'cactus-middle' {$cells=@(@(8,64,8,7),@(8,65,8,127),@(8,66,8,127),@(8,67,8,127));$action=@(8,66,8,0)}
  'ivy-wall' {$cells=@(@(8,65,9,3),@(8,65,8,197));$action=@(8,65,9,0)}
  'ivy-chain' {$cells=@(@(8,68,9,3),@(8,68,8,197),@(8,67,8,197),@(8,66,8,197));$action=@(8,68,9,0)}
  'ivy-opposite-above' {$cells=@(@(8,67,9,3),@(8,67,8,197),@(8,66,8,(197-bor(2-shl14))),@(9,66,8,3));$action=@(9,66,8,0)}
  'magma-tree' {$cells=@(@(9,65,8,9),@(9,66,8,9),@(9,67,8,12));$action=@(8,65,8,92)}
 }
 Set-Cells $cells;$sub.ChangeCell([int]$action[0],[int]$action[1],[int]$action[2],[int]$action[3])
 for($i=0;$i-lt8;$i++){$sub.ProcessModifiedCells()}
 $support+=,[ordered]@{name=$kind;initial=$cells;action=$action;cells=(Snapshot-Cells);drops=@($pickables.Pickables|ForEach-Object{,@($_.Value,$_.Count,$_.Position.X,$_.Position.Y,$_.Position.Z)})}
}
$doc=[ordered]@{format='TERRAIN-FEEDBACK24/1';assemblies=$hashes;meshes=$meshCases;flows=$flows;leaves=$leaf;support=$support}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json $doc -Depth 22 -Compress))
Write-Host "Original six-face meshes $($meshCases.Count), stepped flows $($flows.Count), leaves $($leaf.Count), support/ignition $($support.Count), cactus vertices $($vertices.Count)"
