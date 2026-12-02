[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/drop-lighting-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_draw_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
$renderer=[Activator]::CreateInstance($engine.GetType('Engine.Graphics.PrimitivesRenderer3D'))
$env=New-ObjectOf 'Game.DrawBlockEnvironmentData';$env.DrawBlockMode=[Enum]::Parse($game.GetType('Game.DrawBlockMode'),'World');$env.BillboardDirection=Vec3 0 0 -1
$identity=$engine.GetType('Engine.Matrix').GetField('Identity',$sf).GetValue($null);$white=$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)
function Draw-Colors([int]$value,[int]$light){
 $renderer.Clear();$env.Light=$light
 $blocks[$value-band1023].DrawBlock($renderer,$value,$white,[single].3,[ref]$identity,$env)
 $colors=[Collections.Generic.List[object]]::new()
 foreach($batch in $renderer.TexturedBatches){foreach($vertex in $batch.TriangleVertices){$c=$vertex.Color;$colors.Add(@([int]$c.R,[int]$c.G,[int]$c.B,[int]$c.A))}}
 return ,$colors.ToArray()
}
$masks=[ordered]@{};$cases=@();$catalog=Get-Content (Join-Path $root 'src/data/creative24.json') -Raw|ConvertFrom-Json
foreach($entry in $catalog.entries){
 $v=[int]$entry.value;$bright=Draw-Colors $v 15;$dark=Draw-Colors $v 0
 if($bright.Count-ne$dark.Count){throw "Geometry changes with lighting: $v"}
 $emissive=@();for($i=0;$i-lt$bright.Count;$i++){if(($bright[$i][0]+$bright[$i][1]+$bright[$i][2])-gt0-and(($bright[$i]-join',')-eq($dark[$i]-join','))){$emissive+=,$i}}
 if($emissive.Count){$masks[[string]$v]=$emissive}
 if($v-in@(3,9,29,31,92,132,139,248,203)){
  foreach($light in @(0,3,8,15)){$cases+=,[ordered]@{value=$v;light=$light;colors=(Draw-Colors $v $light)}}
 }
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'emissive.json'),(ConvertTo-Json $masks -Depth 8 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json ([ordered]@{format='DROP-LIGHT24/1';assemblies=$hashes;cases=$cases}) -Depth 12 -Compress))
Write-Host "Original world DrawBlock: $($catalog.entries.Count) values, $($masks.Count) emissive masks, $($cases.Count) lighting cases"
