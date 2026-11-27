[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputFile=(Join-Path $PSScriptRoot '../src/data/block-debris24.json'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_on_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory (Join-Path $PSScriptRoot '../target/block-debris-properties') -SetupOnly
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
Initialize-ReferenceShapes
function Color-Bytes($c){return ,@([int]$c.R,[int]$c.G,[int]$c.B,[int]$c.A)}
function Period($values){
 for($n=1;$n-le$values.Count;$n*=2){$same=$true;for($i=$n;$i-lt$values.Count;$i++){if($values[$i]-ne$values[$i%$n]){$same=$false;break}};if($same){return ,@($values[0..($n-1)])}}
 throw 'No property period'
}
function Static-Helper($type,[string]$name){
 while($type){$m=$type.GetMethod($name,([Reflection.BindingFlags]'Public,NonPublic,Static,DeclaredOnly'),$null,[type[]]@([int]),$null);if($m){return $m};$type=$type.BaseType};return $null
}
$maps=[ordered]@{};$mapType=$game.GetType('Game.BlockColorsMap')
foreach($field in $mapType.GetFields($sf)){
 if($field.FieldType-ne$mapType){continue};$map=$field.GetValue($null);$colors=@();foreach($c in (Read-Field $map 'm_map')){$colors+=,(Color-Bytes $c)};$maps[$field.Name]=$colors
}
$palette=@();foreach($c in $game.GetType('Game.WorldPalette').GetField('DefaultColors',$sf).GetValue($null)){$palette+=,(Color-Bytes $c)}
$fabric=@();foreach($c in $game.GetType('Game.SubsystemPalette').GetField('m_defaultFabricColors',$sf).GetValue($null)){$fabric+=,(Color-Bytes $c)}
Add-Type -TypeDefinition @"
using System;
public static class BlockDebrisPropertyProbe {
 static int[] Reduce(int[] a) {
  for(int n=1;n<=a.Length;n*=2) {bool same=true;for(int i=n;i<a.Length;i++) if(a[i]!=a[i%n]) {same=false;break;} if(same) {var result=new int[n];Array.Copy(a,result,n);return result;}}
  throw new Exception("No integer property period");
 }
 public static int[] Slots(Func<int,int,int> f,int id,int face) {var a=new int[262144];for(int d=0;d<a.Length;d++) a[d]=f(face,id|(d<<14));return Reduce(a);}
 public static int[] Integers(Func<int,int> f) {var a=new int[262144];for(int d=0;d<a.Length;d++) a[d]=f(d);return Reduce(a);}
 public static int[] NullableIntegers(Func<int,int?> f) {var a=new int[262144];for(int d=0;d<a.Length;d++) a[d]=f(d)??-1;return Reduce(a);}
 public static bool[] Booleans(Func<int,bool> f) {var a=new int[262144];for(int d=0;d<a.Length;d++) a[d]=f(d)?1:0;var b=Reduce(a);return Array.ConvertAll(b,v=>v!=0);}
}
"@
$output=@();$leavesType=$game.GetType('Game.LeavesBlock');$deciduousType=$game.GetType('Game.DeciduousLeavesBlock')
foreach($block in $blocks){
 if(!$block-or$block.BlockIndex-lt0-or$block.BlockIndex-ge1024){continue}
 $id=[int]$block.BlockIndex;if($output.id-contains$id){continue}
 $type=$block.GetType();$factory=$type.GetMethod('CreateDebrisParticleSystem').DeclaringType.Name
 $colorMethod=Static-Helper $type 'GetColor';$wildMethod=Static-Helper $type 'GetIsWild';$sizeMethod=Static-Helper $type 'GetSize'
 $face=if($factory-in@('SlabBlock','StairsBlock')){0}else{4}
 $slots=@([BlockDebrisPropertyProbe]::Slots($type.GetMethod('GetFaceTextureSlot').CreateDelegate([Func[int,int,int]],$block),$id,$face))
 $colors=@();$wild=@();$sizes=@()
 if($colorMethod-and$factory-in@('PaintedCubeBlock','AttachedSignBlock','PostedSignBlock','FenceBlock','FenceGateBlock','SlabBlock','StairsBlock','CarpetBlock')){if($colorMethod.ReturnType-eq[int]){$colors=@([BlockDebrisPropertyProbe]::Integers($colorMethod.CreateDelegate([Func[int,int]])))}else{$colors=@([BlockDebrisPropertyProbe]::NullableIntegers($colorMethod.CreateDelegate([Func[int,Nullable[int]]])))} }
 if($wildMethod-and$factory-in@('RyeBlock','CottonBlock')){$wild=@([BlockDebrisPropertyProbe]::Booleans($wildMethod.CreateDelegate([Func[int,bool]])))}
 if($sizeMethod-and$factory-eq'BasePumpkinBlock'){$sizes=@([BlockDebrisPropertyProbe]::Integers($sizeMethod.CreateDelegate([Func[int,int]])))}
 $slotDefault=$null;$slotExceptions=@()
 if($slots.Count-gt4096){$slotDefault=[int](($slots|Group-Object|Sort-Object Count -Descending|Select-Object -First 1).Name);for($i=0;$i-lt$slots.Count;$i++){if($slots[$i]-ne$slotDefault){$slotExceptions+=,@($i,$slots[$i])}};$slots=@()}
 $coloredSlot=$null
 if($factory-in@('AttachedSignBlock','PostedSignBlock','FenceBlock','FenceGateBlock','SlabBlock','StairsBlock')){$coloredSlot=Read-Field $block 'm_coloredTextureSlot'}
 $materials=$null;$materialSlots=$null
 if($factory-eq'PressurePlateBlock'){$m=Static-Helper $type 'GetMaterial';$materials=@([BlockDebrisPropertyProbe]::Integers($m.CreateDelegate([Func[int,int]])));$materialSlots=Read-Field $block 'm_textureSlotsByMaterial'}
 $leaf=$null
 if($deciduousType.IsAssignableFrom($type)){
  $map=Read-Field $block 'BlockColorsMap';$mapName=@($mapType.GetFields($sf)|Where-Object{$_.FieldType-eq$mapType-and[object]::ReferenceEquals($_.GetValue($null),$map)}|ForEach-Object{$_.Name});if($mapName.Count-ne1){throw 'Unknown leaves map'}
  $leaf=[ordered]@{map=$mapName[0];spring=(Color-Bytes (Read-Field $block 'SpringColor'));autumn1=(Color-Bytes (Read-Field $block 'AutumnColor1'));autumn2=(Color-Bytes (Read-Field $block 'AutumnColor2'));speed=(Read-Field $block 'AutumnSpeedupFactor');lightening=(Read-Field $block 'AutumnTransitionLightening')}
 }
 $output+=,[ordered]@{id=$id;type=$type.Name;factory=$factory;leaf=$leavesType.IsAssignableFrom($type);scale=$block.DestructionDebrisScale;default_slot=$block.DefaultTextureSlot;colored_slot=$coloredSlot;materials=$materials;material_slots=$materialSlots;slots=@($slots);slot_default=$slotDefault;slot_exceptions=$slotExceptions;colors=$(if($colors.Count){Period $colors}else{$null});wild=$(if($wild.Count){Period $wild}else{$null});sizes=$(if($sizes.Count){Period $sizes}else{$null});deciduous=$leaf}
}
$doc=[ordered]@{format='BLOCKDEBRIS-PROPERTIES24/1';assemblies=$hashes;scope='Actual original registered block types, ancestry, destruction scales, virtual face texture slots and static color/wild/size helpers over all 262144 packed data values, sampled with delegates to the unchanged original methods and losslessly reduced to power-of-two periods. Original climate color maps, palette/fabric colors and deciduous leaf constants. No method patches.';maps=$maps;palette=$palette;fabric=$fabric;blocks=$output}
[IO.File]::WriteAllText($OutputFile,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress))
Write-Host "Exported $($output.Count) block properties; leaf IDs: $((@($output|Where-Object leaf|ForEach-Object id))-join',')"
