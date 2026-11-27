[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/thermal24'),[switch]$SetupOnly,[switch]$ReuseSetup)
$ErrorActionPreference='Stop';$thermalSetupOnly=$SetupOnly
if(!$ReuseSetup){. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly}
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
$doorBlocks=@($blocks|Where-Object{$game.GetType('Game.DoorBlock').IsInstanceOfType($_)})
$thermalModels=@('Furnace','Campfire','Thermometer')+@($doorBlocks|ForEach-Object{(Read-Field $_ 'm_modelName').Substring(7)}|Select-Object -Unique)
Initialize-ReferenceShapes -ExtraModels $thermalModels -ExtraOnly
foreach($b in (@($blocks[64],$blocks[65],$blocks[209],$blocks[120])+$doorBlocks)){$b.Initialize()}
function P3($p){[Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]$p[0],[int]$p[1],[int]$p[2]))}
function Setup-Thermal($case){
 $normalized=@();$pending=@();foreach($b in $case.boxes){if($b-is[Array]){if($pending.Count-or$b.Count-ne7){throw 'Malformed thermal box'};$normalized+=,$b}else{$pending+=,$b;if($pending.Count-eq7){$normalized+=,$pending;$pending=@()}}};if($pending.Count){throw 'Incomplete thermal box'};$case.boxes=$normalized

 Initialize-ReferenceExplosions
 $script:meters=New-ObjectOf 'Game.SubsystemMetersBlockBehavior';$script:clock=New-Blank 'Game.SubsystemTime';$script:weather=New-ObjectOf 'Game.SubsystemWeather';$script:sky=New-Blank 'Game.SubsystemSky'
 Set-Property $weather 'SubsystemTerrain' $exSub;Set-Property $weather 'PrecipitationIntensity' ([single]$case.rain);Set-Property $sky 'SkyLightIntensity' ([single]$(if($case.ContainsKey('sky')){$case.sky}else{1}))
 $project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 foreach($s in @($exSub,$clock,$weather,$sky)){$subs.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $subs;Set-Field $meters 'm_project' $project
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$meters.GetType().GetMethod('Load',$flags).Invoke($meters,(,$values))|Out-Null
 if($case.ContainsKey('chunks')){$chunks=$case.chunks}else{$chunks=@(@(-1,-1),@(-1,0),@(-1,1),@(0,-1),@(0,0),@(0,1),@(1,-1),@(1,0),@(1,1))}
 $temp=if($case.ContainsKey('temperature')){[int]$case.temperature}else{12};$humidity=if($case.ContainsKey('humidity')){[int]$case.humidity}else{12}
 foreach($k in $chunks){$chunk=$exTerrain.AllocateChunk([int]$k[0],[int]$k[1]);$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),$(if($case.not_ready){'InvalidContents1'}else{'InvalidLight'}));for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){$chunk.SetTemperatureFast($x,$z,$temp);$chunk.SetHumidityFast($x,$z,$humidity)}}}
 $exTerrain.SeasonTemperature=[int]$case.season
 foreach($b in $case.boxes){for($x=$b[0];$x-le$b[3];$x++){for($y=$b[1];$y-le$b[4];$y++){for($z=$b[2];$z-le$b[5];$z++){$exTerrain.SetCellValueFast($x,$y,$z,[int]$b[6])}}}}
 foreach($chunk in $exTerrain.AllocatedChunks){for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){
  $top=0;if($case.ContainsKey('top')){$top=[int]$case.top}else{for($y=255;$y-ge0;$y--){if($chunk.GetCellContentsFast($x,$y,$z)-ne0){$top=$y;break}}};$chunk.SetTopHeightFast($x,$z,$top)
 }}}
 $script:thermalTemperature=$temp;$script:thermalHumidity=$humidity
}
if($thermalSetupOnly){return}
$props=@();for($i=0;$i-lt1024;$i++){
 $b=$blocks[$i];$collision=@();if($game.GetType('Game.DoorBlock').IsInstanceOfType($b)){foreach($data in 0..15){$boxes=@();foreach($box in $b.GetCustomCollisionBoxes($null,($i-bor($data-shl14)))){$boxes+=,@($box.Min.X,$box.Min.Y,$box.Min.Z,$box.Max.X,$box.Max.Y,$box.Max.Z)};$collision+=,$boxes}}
 $props+=,[ordered]@{heat=$b.GetHeat($i-bor(1-shl14));heat_zero=$b.GetHeat($i);blocker=$b.IsHeatBlocker($i);blocker_open=$b.IsHeatBlocker($i-bor(4-shl14));water=$game.GetType('Game.WaterBlock').IsInstanceOfType($b);ice=$game.GetType('Game.IceBlock').IsInstanceOfType($b);transparent=$b.IsTransparent;collidable=$b.IsCollidable;collision=$collision}
}
$door=0..1023|Where-Object{$props[$_].blocker-ne$props[$_].blocker_open}|Select-Object -First 1
$room=@(@(-3,64,-3,3,69,3,3),@(-2,65,-2,2,68,2,0))
$cases=@(
 @{name='open_day';boxes=,@(-4,64,-4,4,64,4,3)},
 @{name='open_night';sky=0;boxes=,@(-4,64,-4,4,64,4,3)},
 @{name='open_rain';temperature=8;rain=1;boxes=,@(-4,64,-4,4,64,4,3)},
 @{name='desert_rain_ignored';temperature=15;humidity=0;rain=1;boxes=,@(-4,64,-4,4,64,4,3)},
 @{name='frozen_snow';temperature=0;season=-4;rain=1;boxes=,@(-4,64,-4,4,64,4,3)},
 @{name='water_center';boxes=,@(0,65,0,0,65,0,18)},
 @{name='water_flow_data';boxes=,@(0,65,0,0,65,0,(18-bor(15-shl14)))},
 @{name='ice_center';boxes=,@(0,65,0,0,65,0,62)},
 @{name='campfire_center_ashes';boxes=,@(0,65,0,0,65,0,209)},
 @{name='campfire_center_lit';boxes=,@(0,65,0,0,65,0,(209-bor(3-shl14)))},
 @{name='room';boxes=$room},
 @{name='room_night';sky=0;boxes=$room},
 @{name='room_fire';boxes=($room+(@(@(1,65,0,1,65,0,(209-bor(3-shl14))))))},
 @{name='room_magma';boxes=($room+(@(@(1,65,0,1,65,0,92))))},
 @{name='room_cold_furnace';boxes=($room+(@(@(1,65,0,1,65,0,64))))},
 @{name='room_lit_furnace';boxes=($room+(@(@(1,65,0,1,65,0,65))))},
 @{name='glass_roof';sky=0;boxes=@(@(-3,64,-3,3,69,3,3),@(-2,65,-2,2,68,2,0),@(-2,69,-2,2,69,2,15))},
 @{name='opaque_heat_screen';boxes=($room+@(@(1,65,0,1,68,0,3),@(2,65,0,2,65,0,92)))},
 @{name='glass_heat_screen';boxes=($room+@(@(1,65,0,1,68,0,15),@(2,65,0,2,65,0,92)))},
 @{name='door_closed';boxes=($room+@(@(3,65,0,3,66,0,$door),@(4,65,0,4,65,0,92)))},
 @{name='door_open';boxes=($room+@(@(3,65,0,3,66,0,($door-bor(4-shl14))),@(4,65,0,4,65,0,92)))},
 @{name='search_cap';top=255;boxes=@()},
 @{name='no_chunks';chunks=@();boxes=@()},
 @{name='one_chunk_missing_neighbors';chunks=,@(0,0);top=255;boxes=,@(15,65,0,15,65,0,104);point=@(15,65,1)},
 @{name='not_ready_radiant';not_ready=$true;boxes=($room+(@(@(1,65,0,1,65,0,(209-bor(3-shl14))))))},
 @{name='radiant_radius7';boxes=@(@(-8,64,-8,8,64,8,3),@(7,65,0,7,65,0,104))},
 @{name='radiant_radius8';boxes=@(@(-8,64,-8,8,64,8,3),@(8,65,0,8,65,0,104))},
 @{name='boundary_top';point=@(0,255,0);top=255;boxes=,@(1,255,0,1,255,0,104)},
 @{name='boundary_bottom';point=@(0,0,0);top=255;boxes=,@(1,0,0,1,0,0,104)},
 @{name='outside_y';point=@(0,-1,0);top=255;boxes=@()},
 @{name='winter_room';temperature=3;season=-24;boxes=$room},
 @{name='thermometer_in_room';boxes=($room+(@(@(0,65,0,0,65,0,120))))}
)
$output=@()
foreach($case in $cases){
 Setup-Thermal $case;$point=if($case.ContainsKey('point')){$case.point}else{@(0,65,0)};$queries=@()
 foreach($input in @(@(0,0),@(12,0),@(24,.2),@(24,10),@(-50,100),@(40,-1))){
  $args=[object[]]@([int]$point[0],[int]$point[1],[int]$point[2],[single]$input[0],[single]$input[1],[single]0,[single]0,[single]0)
  $meters.GetType().GetMethod('CalculateTemperature').Invoke($meters,$args)|Out-Null
  $queue=Read-Field $meters 'm_toVisit';$trace=@();for($j=0;$j-lt$queue.Count;$j++){$trace+=,$queue.Array[$j]}
  $queries+=,[ordered]@{meter=[single]$input[0];insulation=[single]$input[1];target=$args[5];flux=$args[6];environment=$args[7];queue=$trace}
 }
 $exportChunks=$null;if($case.ContainsKey('chunks')){$exportChunks=$case.chunks}
 $output+=,[ordered]@{name=$case.name;point=$point;temperature=$thermalTemperature;humidity=$thermalHumidity;season=[int]$case.season;rain=[single]$case.rain;sky=[single]$(if($case.ContainsKey('sky')){$case.sky}else{1});top=$(if($case.ContainsKey('top')){$case.top}else{$null});chunks=$exportChunks;ready=(!$case.not_ready);boxes=$case.boxes;queries=$queries}
 Write-Host "Exported original CalculateTemperature $($case.name)"
}
$altitude=@();foreach($y in -10..266){$altitude+=,$game.GetType('Game.SubsystemWeather').GetMethod('GetTemperatureAdjustmentAtHeight',$sf).Invoke($null,@([int]$y))}
$info=New-Blank 'Game.SubsystemGameInfo';$tod=New-ObjectOf 'Game.SubsystemTimeOfDay';$settings=New-ObjectOf 'Game.WorldSettings';Set-Property $info 'WorldSettings' $settings;Set-Field $tod 'm_subsystemGameInfo' $info;$tod.GetType().GetMethod('UpdateStarts',$flags).Invoke($tod,@())|Out-Null;$sky=New-Blank 'Game.SubsystemSky'
# Inject a fixture dependency through an instance-field setter. Reflection.SetValue on
# this type initializes unrelated static GPU shaders; neither original method is patched.
$setterMethod=[Reflection.Emit.DynamicMethod]::new('SetReferenceSkyTime',[void],[type[]]@([object],[object]),[object].Module,$true)
$il=$setterMethod.GetILGenerator();$il.Emit([Reflection.Emit.OpCodes]::Ldarg_0);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$sky.GetType());$il.Emit([Reflection.Emit.OpCodes]::Ldarg_1);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$tod.GetType());$il.Emit([Reflection.Emit.OpCodes]::Stfld,$sky.GetType().GetField('m_subsystemTimeOfDay',$flags));$il.Emit([Reflection.Emit.OpCodes]::Ret)
$setterMethod.CreateDelegate([Action[object,object]]).Invoke($sky,$tod)
$skyCalculation=$sky.GetType().GetMethod('CalculateLightIntensity',$flags).CreateDelegate([Func[single,single]],$sky);$skyFrames=@()
for($t=0;$t-le2400;$t+=5){Set-Property $info 'TotalElapsedGameTime' ([double]$t);$skyFrames+=,[ordered]@{time=$t;value=$skyCalculation.Invoke([single]$tod.TimeOfDay)}}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='THERMAL24/1';assemblies=$hashes;scope='Unmodified Meters Load/CalculateTemperature, real weather shaft query and terrain rays; explicit climate/height/ready state and BFS queues. No GPU/audio.';properties=$props;altitude=$altitude;sky_frames=$skyFrames;cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;queries=($cases.Count*6);properties=$props.Count}) -Depth 10))
$runtimeProps=Join-Path $root 'src/data/thermal24.json';$json=ConvertTo-Json -InputObject $props -Depth 10 -Compress;if(!(Test-Path $runtimeProps)-or[IO.File]::ReadAllText($runtimeProps)-cne$json){[IO.File]::WriteAllText($runtimeProps,$json)}
