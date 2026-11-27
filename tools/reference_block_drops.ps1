function Reference-Drops($block,[int]$value,[int]$next,[int]$tool){
 $list=[Activator]::CreateInstance([System.Collections.Generic.List`1].MakeGenericType($game.GetType('Game.BlockDropValue')))
 $call=[object[]]@($null,$value,$next,$tool,$list,$false)
 $block.GetType().GetMethod('GetDropValues').Invoke($block,$call)|Out-Null
 [ordered]@{drops=@($list|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count}});debris=[bool]$call[5]}
}
function Export-ReferenceDropMetadata {
 $special=@('Block','PaintedCubeBlock','GravelBlock','DeciduousLeavesBlock','EvergreenLeavesBlock','RyeBlock','CottonBlock','BasePumpkinBlock','PumpkinBlock','CairnBlock','SnowBlock','TallGrassBlock','FlowerBlock','FallenLeavesBlock','WireBlock')
 $records=@()
 foreach($i in 0..1023){
  $b=$blocks[$i];$method=$b.GetType().GetMethod('GetDropValues').DeclaringType;$name=$method.Name
  $r=[ordered]@{id=$i;index=$b.BlockIndex;method=$name;required_tool=$b.RequiredToolLevel;drop_id=$b.DefaultDropContent;drop_count=$b.DefaultDropCount;xp_count=$b.DefaultExperienceCount;debris=($b.DestructionDebrisScale-gt0)}
  if($name-notin$special){
   $zero=Reference-Drops $b $i 0 ([int]::MaxValue);$allValue=$i-bor(262143-shl14);$high=Reference-Drops $b $allValue 0 ([int]::MaxValue)
   if($zero.drops.Count-ne1-or$high.drops.Count-ne1){throw "Expected single mask drop $i $name"}
   $r.zero=$zero.drops[0].value;$r.high=$high.drops[0].value;$r.count=$high.drops[0].count;$r.clear_xor=@()
   foreach($bit in 0..17){$data=262143-bxor(1-shl$bit);$d=Reference-Drops $b ($i-bor($data-shl14)) 0 ([int]::MaxValue);$r.clear_xor+=,($high.drops[0].value-bxor$d.drops[0].value)}
   $r.flag=0;$get=$method.GetMethod('GetColor',$sf)
   if($name-notin@('FenceBlock','FenceGateBlock')-and$get-and$get.ReturnType.IsGenericType-and$get.ReturnType.GetGenericTypeDefinition()-eq[Nullable``1]){
    foreach($bit in 0..17){$c=$get.Invoke($null,@([int](1-shl$bit)));if($null-ne$c){$r.flag=$r.flag-bor(1-shl$bit)}}
   }
   $low=Reference-Drops $b $i 0 0;$r.guard=($low.drops.Count-eq0-and$b.RequiredToolLevel-gt0)
   $r.full_block=$(if($name-eq'SlabBlock'){Read-Field $b 'm_fullBlockIndex'}else{0})
  }
  $records+=,$r
 }
 return ,$records
}
