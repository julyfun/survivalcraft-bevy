[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/ice-body-reference-v1'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
$profiles=[ordered]@{}
foreach($vd in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if($vd.DatabaseObject.Name-eq'Player'-or($vd.ContainsKey('FishModel')-and$vd['FishModel']['ModelName'])){$profiles[$vd.DatabaseObject.Name]=[bool]$vd['Body']['CanEmbedInIce']}
}
function Read-BodyField($object,[string]$name){$type=$object.GetType();while($type){$f=$type.GetField($name,$flags);if($f){return $f.GetValue($object)};$type=$type.BaseType};throw "Missing $name"}
function V($v){return ,@($v.X,$v.Y,$v.Z)}
$cases=@(
 @{name='two_contacts_freeze';allow=$true;counter=0;volume=$true;touch=$false;start=0.5;melt=0;ticks=4},
 @{name='saved_contact_freezes_immediately';allow=$true;counter=1;volume=$true;touch=$false;start=0.5;melt=0;ticks=3},
 @{name='melt_resets_counter';allow=$true;counter=0;volume=$true;touch=$false;start=0.5;melt=4;ticks=6},
 @{name='non_embeddable_body';allow=$false;counter=0;volume=$true;touch=$false;start=0.5;melt=0;ticks=2},
 @{name='no_ice_resets_saved_counter';allow=$true;counter=7;volume=$false;touch=$false;start=0.5;melt=0;ticks=2},
 @{name='maximum_x_exact_touch';allow=$true;counter=0;volume=$false;touch=$true;start=0.7;melt=0;ticks=1},
 @{name='maximum_x_overlaps';allow=$true;counter=0;volume=$false;touch=$true;start=0.701;melt=0;ticks=1},
 @{name='maximum_x_separated';allow=$true;counter=0;volume=$false;touch=$true;start=0.699;melt=0;ticks=1}
)
$traces=@()
foreach($case in $cases){
 $terrain=New-ObjectOf 'Game.Terrain';$sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 for($cx=-1;$cx-le1;$cx++){for($cz=-1;$cz-le1;$cz++){$chunk=$terrain.AllocateChunk($cx,$cz);$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
 if($case.volume){for($x=-1;$x-le1;$x++){for($y=64;$y-le67;$y++){for($z=-1;$z-le1;$z++){$terrain.SetCellValueFast($x,$y,$z,62)}}}}
 if($case.touch){$terrain.SetCellValueFast(1,65,0,62)}
 $body=New-ObjectOf 'Game.ComponentBody';$clock=New-Blank 'Game.SubsystemTime';$bodies=New-ObjectOf 'Game.SubsystemBodies'
 $audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $clock;Set-Field $body 'm_subsystemAudio' $audio
 $moving=New-Blank 'Game.SubsystemMovingBlocks';$f=$moving.GetType().GetField('m_movingBlockSets',$flags);$f.SetValue($moving,[Activator]::CreateInstance($f.FieldType))
 $fluid=New-Blank 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub
 foreach($pair in @(@('m_subsystemTerrain',$sub),@('m_subsystemTime',$clock),@('m_subsystemBodies',$bodies),@('m_subsystemMovingBlocks',$moving),@('m_subsystemFluidBlockBehavior',$fluid))){Set-Field $body $pair[0] $pair[1]}
 $body.Position=Vec3 $case.start 65.2 0.5;$body.Rotation=[Activator]::CreateInstance($engine.GetType('Engine.Quaternion'),@([single]0,[single]0,[single]0,[single]1))
 Set-Property $body 'BoxSize' (Vec3 0.6 0.3 0.6);Set-Property $body 'Mass' ([single]1);Set-Property $body 'Density' ([single]1)
 Set-Property $body 'AirDrag' (Vec2 0 0);Set-Property $body 'WaterDrag' (Vec2 0 0)
 $body.IsGravityEnabled=$false;$body.IsGroundDragEnabled=$false;$body.IsWaterDragEnabled=$false;$body.IsSmoothRiseEnabled=$false
 Set-Property $body 'CanEmbedInIce' $case.allow;Set-Field $body 'm_embeddedInIceCounter' ([int]$case.counter)
 $initial=[ordered]@{position=(V $body.Position);velocity=(V $body.Velocity);allow=$case.allow;counter=$case.counter;size=(V $body.BoxSize)};$rows=@();$dt=[single](1./30.)
 for($tick=1;$tick-le$case.ticks;$tick++){
  if($tick-eq$case.melt){for($x=-1;$x-le1;$x++){for($y=64;$y-le67;$y++){for($z=-1;$z-le1;$z++){$terrain.SetCellValueFast($x,$y,$z,0)}}}}
  Set-Field $clock 'm_gameTime' ([double]($tick*[double]$dt));Set-Field $clock 'm_gameTimeDelta' $dt
  try{$body.Update($dt)}catch{Write-Host $_.Exception.ToString();throw}
  $rows+=,[ordered]@{tick=$tick;position=(V $body.Position);velocity=(V $body.Velocity);counter=(Read-BodyField $body 'm_embeddedInIceCounter');embedded=$body.IsEmbeddedInIce}
 }
 $save=$body.GetType().GetMethod('Save',$flags);$parameters=$save.GetParameters();$vd=[Activator]::CreateInstance($parameters[0].ParameterType)
 $ctor=$parameters[1].ParameterType.GetConstructors($flags)[0];$ids=[Activator]::CreateInstance($ctor.GetParameters()[0].ParameterType)
 $arguments=New-Object object[] 1;$arguments[0]=$ids;$map=$ctor.Invoke($arguments)
 $save.Invoke($body,@($vd,$map))|Out-Null
 $traces+=,[ordered]@{name=$case.name;initial=$initial;volume=$case.volume;touch=$case.touch;melt=$case.melt;dt=$dt;frames=$rows;saved_counter=$vd['EmbeddedInIceCounter']}
 Write-Host "Executed original ice body $($case.name)"
}
$result=[ordered]@{format='ICEBODY24/1';assemblies=$hashes;profiles=$profiles;scope='Unmodified original Body.Update and Save with declared valid terrain chunks, no gravity/drag or neighbours; no movement-controller or full health claim.';traces=$traces}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $result -Depth 30 -Compress))
