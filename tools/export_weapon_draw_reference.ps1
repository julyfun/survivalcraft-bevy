[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/weapon-draw-reference'))
$ErrorActionPreference='Stop'
# Controlled legal states, with zero wear. The original DrawBlock computes every
# vertex; canonical zero states stay in the frozen 1596-item data set.
$values=@()
foreach($draw in 0..15){
 foreach($arrow in @(-1,0,1,2,3,4,8)){$value=191-bor(($draw-bor(($arrow+1)-shl4))-shl14);if($value-ne191){$values+=,$value}}
 foreach($bolt in @(-1,5,6,7)){$value=200-bor(($draw-bor(($bolt+1)-shl4))-shl14);if($value-ne200){$values+=,$value}}
}
$values+=,(212-bor(4-shl14))
if($values.Count-ne175){throw 'Wrong controlled weapon-state count'}
. (Join-Path $PSScriptRoot 'export_draw_reference.ps1') -OutputDirectory $OutputDirectory -Values $values
