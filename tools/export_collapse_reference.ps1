[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/collapse-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_draw_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.SettingsManager').GetProperty('Brightness',$sf).SetValue($null,[single]0.5)
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Setup-Collapse([bool]$living=$true,[int]$sky=15){
 Initialize-ReferenceExplosions
 $script:clock=New-Blank 'Game.SubsystemTime'
 Set-Field $exSub 'm_subsystemPickables' (Read-Field $ex 'm_subsystemPickables')
 Set-Field $exSub 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $script:materialAudio=New-ObjectOf 'Game.SubsystemSoundMaterials';Set-Field $materialAudio 'm_subsystemTerrain' $exSub
 Set-Field $materialAudio 'm_impactsSoundsValuesDictionary' ([Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary')))
 $script:moving=New-ObjectOf 'Game.SubsystemMovingBlocks';Set-Field $moving 'm_subsystemTerrain' $exSub;Set-Field $moving 'm_subsystemTime' $clock
 $script:collapse=New-ObjectOf 'Game.SubsystemCollapsingBlockBehavior';Set-Property $collapse 'SubsystemTerrain' $exSub
 $info=New-Blank 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$settings.EnvironmentBehaviorMode=[Enum]::ToObject($game.GetType('Game.EnvironmentBehaviorMode'),[int](!$living));Set-Property $info 'WorldSettings' $settings
 Set-Field $collapse 'm_subsystemGameInfo' $info;Set-Field $collapse 'm_subsystemMovingBlocks' $moving;Set-Field $collapse 'm_subsystemSoundMaterials' $materialAudio
 foreach($event in @(@('Stopped','MovingBlocksStopped'),@('CollidedWithTerrain','MovingBlocksCollidedWithTerrain'))){
  $e=$moving.GetType().GetEvent($event[0]);$method=$collapse.GetType().GetMethod($event[1],$flags)
  $e.AddEventHandler($moving,[Delegate]::CreateDelegate($e.EventHandlerType,$collapse,$method))
 }
 foreach($x in -2..2){foreach($z in -2..2){$chunk=$exTerrain.GetChunkAtCell($x*16,$z*16);if(!$chunk){$chunk=$exTerrain.AllocateChunk($x,$z)};$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid');[Array]::Fill((Read-Field $chunk 'Cells'),[int]($sky-shl10))}}
 foreach($x in -2..2){foreach($z in -2..2){$exTerrain.SetCellValueFast($x,64,$z,3)}}
}
Setup-Collapse
$supportMethod=$collapse.GetType().GetMethod('IsCollapseSupportBlock',$flags);$destructMethod=$collapse.GetType().GetMethod('IsCollapseDestructibleBlock',$sf)
$rules=@();foreach($id in 0..1023){foreach($d in @(0,1,2,3,4,5,7,8,12,15,16,31)){
 $value=$id-bor($d-shl14)
 try{$support=$supportMethod.Invoke($collapse,@([int]$value));$destruct=$destructMethod.Invoke($null,@([int]$value))}catch{continue}
 $rules+=,@($value,$support,$destruct)
}}
$meshes=@();$cases=@();foreach($case in @(
 @{name='neighbor-bottom';notify=70},@{name='night-air';notify=70;sky=3},@{name='neighbor-middle';notify=71},@{name='neighbor-top';notify=72},
 @{name='no-neighbor-event'},@{name='supported';notify=70;support=3},@{name='static-environment';notify=70;static=$true},
 @{name='pass-through-water';notify=70;obstacle=18},@{name='break-grass';notify=70;obstacle=19},@{name='land-on-slab';notify=70;obstacle=52}
)){
 $sky=if($case.ContainsKey('sky')){[int]$case.sky}else{15};Setup-Collapse (!$case.static) $sky
 foreach($entry in @(@(70,7),@(71,6),@(72,7))){$exTerrain.SetCellValueFast(0,$entry[0],0,$entry[1])}
 if($case.support){$exTerrain.SetCellValueFast(0,69,0,[int]$case.support)}
 if($case.obstacle){$exTerrain.SetCellValueFast(0,67,0,[int]$case.obstacle)}
 if($case.notify){$collapse.OnNeighborBlockChanged(0,[int]$case.notify,0,1,[int]$case.notify,0)}
 $frames=@();foreach($tick in 0..149){
  $dt=[single](1./30.);Set-Field $clock 'm_gameTimeDelta' $dt
  $moving.Update($dt)
  $sets=@();foreach($s in $moving.MovingBlockSets){$sets+=,[ordered]@{position=(V $s.Position);speed=$s.Speed;velocity=(V $s.CurrentVelocity);blocks=@($s.Blocks|ForEach-Object{@($_.Value,$_.Offset.X,$_.Offset.Y,$_.Offset.Z)})}}
  if($tick-in@(0,1,2,4,9,14,19,24,29,34,39,59,89,119,149)){
   $column=@();foreach($y in 64..73){$column+=,$exTerrain.GetCellContents(0,$y,0)}
   $frames+=,[ordered]@{tick=$tick+1;sets=$sets;column=$column}
   if($case.name-in@('neighbor-bottom','night-air')-and$tick-in@(0,24,39)){
    foreach($s in $moving.MovingBlockSets){
     $terrain=New-ObjectOf 'Game.Terrain';foreach($x in 0..1){foreach($z in 0..1){$null=$terrain.AllocateChunk($x,$z)}}
     $generator=[Activator]::CreateInstance($game.GetType('Game.BlockGeometryGenerator'),@($terrain,$exSub,$null,$null,$null,$null));Set-Field $moving 'm_blockGeometryGenerator' $generator
     $moving.GetType().GetMethod('GenerateGeometry',$flags).Invoke($moving,@($s))|Out-Null
     $points=@();$colors=@();foreach($v in $s.Vertices){$points+=,@(($v.X+$s.GeometryOffset.X),($v.Y+$s.GeometryOffset.Y),($v.Z+$s.GeometryOffset.Z));$colors+=,@([int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B)}
     $meshes+=,[ordered]@{sky=$sky;position=(V $s.Position);velocity=(V $s.CurrentVelocity);points=$points;colors=$colors;indices=@($s.Indices)}
     $terrain.Dispose();Set-Field $moving 'm_blockGeometryGenerator' $null
    }
   }
  }
 }
 $cases+=,[ordered]@{name=$case.name;notify=$case.notify;living=(!$case.static);support=$case.support;obstacle=$case.obstacle;frames=$frames}
 Write-Host "Original collapse $($case.name) complete"
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json ([ordered]@{format='COLLAPSE24/1';assemblies=$hashes;rules=$rules;cases=$cases;meshes=$meshes}) -Depth 20 -Compress))
