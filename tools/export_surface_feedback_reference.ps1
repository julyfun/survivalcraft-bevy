[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/surface-feedback-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_draw_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single].5)
$anim=New-ObjectOf 'Game.SubsystemAnimatedTextures'
$clock=New-Blank 'Game.SubsystemTime';Set-Field $anim 'm_subsystemTime' $clock
$tex=New-Blank 'Game.SubsystemBlocksTexture';Set-Property $tex 'BlocksTexture' $blockTexture;Set-Field $anim 'm_subsystemBlocksTexture' $tex
$target=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.RenderTarget2D'));Set-Property $target 'Width' 512;Set-Property $target 'Height' 512;Set-Field $anim 'm_animatedBlocksTexture' $target
Set-Field $anim 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
$renderer=Read-Field $anim 'm_primitivesRenderer';$frames=@()
foreach($tick in 0..240){
 $t=$tick/60.;$dt=if($tick){[single](1./60.)}else{[single]0}
 Set-Field $clock 'm_gameTime' ([double]$t);Set-Field $clock 'm_gameTimeDelta' $dt
 $renderer.Clear()
 foreach($method in @('AnimateWaterBlocksTexture','AnimateMagmaBlocksTexture')){$anim.GetType().GetMethod($method,$flags).Invoke($anim,@())|Out-Null}
 if($tick-in@(0,1,15,30,59,60,61,90,119,120,121,150,180,210,239,240)){
  $quads=@();foreach($batch in $renderer.TexturedBatches){for($i=0;$i-lt$batch.TriangleVertices.Count;$i+=4){
   $a=$batch.TriangleVertices.Array[$i];$b=$batch.TriangleVertices.Array[$i+2]
   $quads+=,@($a.Position.X,$a.Position.Y,$b.Position.X,$b.Position.Y,$a.TexCoord.X,$a.TexCoord.Y,$b.TexCoord.X,$b.TexCoord.Y,[int]$a.Color.R)
  }}
  $frames+=,[ordered]@{tick=$tick;time=$t;quads=$quads}
 }
}
$lamp=$blocks[139];$meta=@()
foreach($lit in 0..1){foreach($face in 0..5){
 $sides=(Read-Field $lamp 'm_sidesBlockMeshes')[$face];$bulb=(Read-Field $lamp $(if($lit){'m_bulbBlockMeshesLit'}else{'m_bulbBlockMeshes'}))[$face]
 $colors=@();$emissive=@();foreach($mesh in @($sides,$bulb)){foreach($v in $mesh.Vertices){$colors+=,@([int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A);$emissive+=,[bool]$v.IsEmissive}}
 $meta+=,[ordered]@{side_count=$sides.Vertices.Count;colors=$colors;emissive=$emissive}
}}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'lamp-materials.json'),(ConvertTo-Json -InputObject $meta -Depth 9 -Compress))
$plant=@();foreach($id in @(197,174)){foreach($data in @(0,1,3,7,8,11,15)){foreach($t in @(0,8,15)){foreach($h in @(0,15)){
 $map=$game.GetType('Game.BlockColorsMap').GetField($(if($id-eq197){'Ivy'}else{'Grass'}),$sf).GetValue($null)
 $c=$map.Lookup([int]$t,[int]$h);if($id-eq174-and!(($data-band8)-ne0)){$c=$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)}
 $plant+=,@(($id-bor($data-shl14)),$t,$h,[int]$c.R,[int]$c.G,[int]$c.B,$blocks[$id].GetFaceTextureSlot(0,($id-bor($data-shl14))))
}}}}
$doc=[ordered]@{format='SURFACE-FEEDBACK24/1';assemblies=[ordered]@{'Survivalcraft.exe'=$hashes['Survivalcraft.exe'];'Engine.dll'=$hashes['Engine.dll']};water_slot=$blocks[18].DefaultTextureSlot;magma_slot=$blocks[92].DefaultTextureSlot;frames=$frames;plants=$plant}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $doc -Depth 12 -Compress))
Write-Host "Original animation queues $($frames.Count), plant probes $($plant.Count), lamp mesh palettes $($meta.Count)"
