[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/weapon-editor-draw'))
$ErrorActionPreference='Stop'
$values=@()
foreach($draw in 0..15){
 foreach($arrow in @(-1,0,1,2,3,4,8)){$values+=,(191-bor(($draw-bor(($arrow+1)-shl4))-shl14))}
 foreach($bolt in @(-1,5,6,7)){$values+=,(200-bor(($draw-bor(($bolt+1)-shl4))-shl14))}
}
$values+=212;$values+=,(212-bor(4-shl14))
if($values.Count-ne178){throw 'Wrong weapon editor state count'}
. (Join-Path $PSScriptRoot 'export_draw_reference.ps1') -OutputDirectory $OutputDirectory -Values $values -WeaponEditorView
