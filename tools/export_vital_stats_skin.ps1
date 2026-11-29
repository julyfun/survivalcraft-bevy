[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/vital-stats-skin'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$vitalSkinShapes=@()
foreach($case in @(@{name='vital-panel';size=@(614,382);panel=$true},@{name='vital-frame';size=@(148,36);frame=$true},@{name='vital-dialog';size=@(700,360);dialog=$true},@{name='vital-factors';size=@(600,380);dialog=$true},@{name='vital-button';size=@(70,60)},@{name='vital-button-pressed';size=@(70,60);pressed=$true},@{name='vital-ok';size=@(160,60)})){
 if($case.frame-or$case.dialog-or$case.panel){
  $w=New-ObjectOf 'Game.BevelledRectangleWidget'
  if($case.dialog){$w.DirectionalLight=[single]0;$w.AmbientLight=[single]1;$w.BevelColor=Color4 128 128 128 255;$w.CenterColor=Color4 0 0 0 255;$w.BevelSize=[single]3;$w.RoundingRadius=[single]10;$w.RoundingCount=4}elseif($case.panel){$w.BevelSize=[single]3}else{$w.BevelSize=[single]-2;$w.CenterColor=Color4 0 0 0 0}
  $w.Size=Vec2 $case.size[0] $case.size[1];$rootWidget=$w
 }else{
  $button=New-ObjectOf 'Game.BevelledButtonWidget';$button.Size=Vec2 $case.size[0] $case.size[1]
  if($case.pressed){Set-Property (Read-Field $button 'm_clickableWidget') 'IsPressed' $true}
  $button.Update();$rootWidget=$button;$w=Read-Field $button 'm_rectangleWidget'
 }
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($rootWidget,@((Vec2 $case.size[0] $case.size[1])))|Out-Null
 $game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($rootWidget,@((Vec2 0 0),(Vec2 $case.size[0] $case.size[1])))|Out-Null
 $dc=New-ObjectOf 'Game.Widget+DrawContext';$w.Draw($dc);$batch=Read-Field $w 'm_flatBatch';$vertices=@()
 foreach($v in $batch.TriangleVertices){$vertices+=,@($v.Position.X,$v.Position.Y,[int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}
 $vitalSkinShapes+=,[ordered]@{name=$case.name;size=$case.size;center_color=@([int]$w.CenterColor.R,[int]$w.CenterColor.G,[int]$w.CenterColor.B,[int]$w.CenterColor.A);vertices=$vertices;indices=@($batch.TriangleIndices)}
}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'shapes.json'),(ConvertTo-Json -InputObject $vitalSkinShapes -Depth 14 -Compress))
$device2.Dispose();$native.Dispose()
