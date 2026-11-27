[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/campfire24'),[switch]$SetupOnly)
$ErrorActionPreference='Stop'
$campfireSetupOnly=$SetupOnly
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
. (Join-Path $PSScriptRoot 'reference_shapes.ps1')
function V($v){return ,@($v.X,$v.Y,$v.Z)}
function Setup-Campfire {
 Initialize-ReferenceExplosions
 $script:camp=New-ObjectOf 'Game.SubsystemCampfireBlockBehavior';$script:clock=New-Blank 'Game.SubsystemTime';$script:weather=New-ObjectOf 'Game.SubsystemWeather';$script:ambient=New-ObjectOf 'Game.SubsystemAmbientSounds';$particles=New-ObjectOf 'Game.SubsystemParticles'
 Set-Property $weather 'SubsystemTerrain' $exSub;Set-Property $weather 'PrecipitationIntensity' ([single]0);Set-Property $ambient 'SubsystemAudio' $exAudio;Set-Field $exAudio 'm_subsystemTime' $clock
 Set-Field $exSub 'm_subsystemPickables' (Read-Field $ex 'm_subsystemPickables');Set-Field $exSub 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 foreach($s in @($exSub,$clock,$particles,$weather,$ambient,$exAudio,$ex)){$subs.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $subs;Set-Field $camp 'm_project' $project
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$camp.GetType().GetMethod('Load',$flags).Invoke($camp,(,$values))|Out-Null
 $script:rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $camp 'm_random' $rng
 $one=[Array]::CreateInstance($game.GetType('Game.SubsystemBlockBehavior'),1);$one[0]=$camp;(Read-Field $exBehaviors 'm_blockBehaviorsByContents')[209]=$one
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$cache.Invoke($null,@('Audio/Sizzles/Probe',[object]::new()))|Out-Null
 for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$null=$exTerrain.AllocateChunk($x,$z)}}
 $script:elapsed=[double]0
}
function Snapshot-Campfire($tick,$result){
 $systems=@();foreach($pair in (Read-Field $camp 'm_particleSystemsByCell').GetEnumerator()){$systems+=,[ordered]@{point=(V $pair.Key);position=(V (Read-Field $pair.Value 'm_position'));size=(Read-Field $pair.Value 'm_size');distance=(Read-Field $pair.Value 'm_maxVisibilityDistance')}}
 $cells=@();foreach($p in @(@(0,65,0),@(1,65,0),@(2,65,0),@(0,64,0))){$cells+=,@($p[0],$p[1],$p[2],$exTerrain.GetCellValue($p[0],$p[1],$p[2]))}
 return [ordered]@{tick=$tick;time=$elapsed;result=$result;cells=$cells;systems=$systems;random=$rng.State;index=(Read-Field $camp 'm_updateIndex');volume=(Read-Field $camp 'm_fireSoundVolume');sounds=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;volume=$_.Volume;pitch=$_.Pitch;time=$_.Time}});explosions=(Get-ExplosionRequests)}
}
if($campfireSetupOnly){return}
$cases=@(
 @{name='dry_burns_to_ashes';ticks=14500;data=15;actions=@()},
 @{name='rain_exposed';ticks=2600;data=15;rain=1;top=65;actions=@()},
 @{name='rain_roof';ticks=2200;data=4;rain=1;top=68;actions=@()},
 @{name='snow_exposed';ticks=2600;data=15;rain=1;top=65;cold=$true;actions=@()},
 @{name='extinguished';ticks=500;data=0;actions=@(@{tick=1;kind='fuel';value=9;count=1})},
 @{name='fractional_fuel';ticks=180;data=1;actions=@(1..80|ForEach-Object{@{tick=$_;kind='fuel';value=23;count=1}})},
 @{name='fuel_full_boundary';ticks=180;data=14;actions=@(@{tick=1;kind='fuel';value=9;count=1},@{tick=2;kind='fuel';value=9;count=1},@{tick=3;kind='fuel';value=3;count=1},@{tick=4;kind='fuel';value=61;count=64},@{tick=5;kind='fuel';value=62;count=1},@{tick=6;kind='fuel';value=85;count=1},@{tick=7;kind='fuel';value=9;count=64})},
 @{name='explosive_first';ticks=2;data=3;actions=@(@{tick=1;kind='fuel';value=105;count=64})},
 @{name='support_removed';ticks=3;data=3;actions=@(@{tick=1;kind='support';value=0})},
 @{name='discard';ticks=3;data=3;actions=@(@{tick=1;kind='discard'})},
 @{name='dictionary_slot_reuse';ticks=950;data=3;actions=@(@{tick=1;kind='write';point=@(1,65,0);value=(209-bor(3-shl14))},@{tick=2;kind='write';point=@(2,65,0);value=(209-bor(3-shl14))},@{tick=3;kind='write';point=@(1,65,0);value=0},@{tick=4;kind='write';point=@(0,65,0);value=(209-bor(4-shl14))},@{tick=5;kind='write';point=@(1,65,0);value=(209-bor(1-shl14))})}
)
$output=@();$timeType=$engine.GetType('Engine.Time')
foreach($case in $cases){
 Setup-Campfire
 foreach($x in 0..2){$exTerrain.SetCellValueFast($x,64,0,3);$exTerrain.SetTemperature($x,0,$(if($case.cold){0}else{8}));$exTerrain.SetHumidity($x,0,12);$exTerrain.SetTopHeight($x,0,$(if($case.ContainsKey('top')){$case.top}else{65}))}
 Set-Property $weather 'PrecipitationIntensity' ([single]$case.rain)
 $exSub.ChangeCell(0,65,0,(209-bor($case.data-shl14)));$exSub.ProcessModifiedCells();$frames=@();$dt=[single](1./30.)
 for($tick=0;$tick-le$case.ticks;$tick++){
  $result=$null
  foreach($a in $case.actions|Where-Object{$_.tick-eq$tick}){switch($a.kind){
   'fuel' {$result=$camp.GetType().GetMethod('AddFuel',$flags).Invoke($camp,@([int]0,[int]65,[int]0,[int]$a.value,[int]$a.count))}
   'support' {$exSub.ChangeCell(0,64,0,[int]$a.value)}
   'write' {$exSub.ChangeCell([int]$a.point[0],[int]$a.point[1],[int]$a.point[2],[int]$a.value)}
   'discard' {$camp.OnChunkDiscarding($exTerrain.GetChunkAtCell(0,0))}
  }}
  if($tick-gt0){$elapsed += [double]$dt;Set-Field $clock 'm_gameTime' $elapsed;Set-Field $clock 'm_gameTimeDelta' $dt;$timeType.GetProperty('FrameStartTime',$sf).SetValue($null,$elapsed);$timeType.GetProperty('FrameDuration',$sf).SetValue($null,$dt);$camp.Update($dt)}
  # DestroyCell's unrelated debris/audio dependencies are absent in the support fixture.
  if($case.name-ne'support_removed'){$exSub.ProcessModifiedCells()}else{if($tick-eq1){$camp.OnNeighborBlockChanged(0,65,0,0,64,0)}}
  if($tick%10-eq0-or$tick-eq$case.ticks-or$case.actions.tick-contains$tick){$frames+=,(Snapshot-Campfire $tick $result)}
 }
 $actions=@();foreach($a in $case.actions){$out=[ordered]@{tick=$a.tick;kind=$a.kind};foreach($k in @('value','count','point')){if($a.ContainsKey($k)){$out[$k]=$a[$k]}};$actions+=,$out}
 $output+=,[ordered]@{name=$case.name;ticks=$case.ticks;data=$case.data;rain=[single]$case.rain;top=$(if($case.ContainsKey('top')){$case.top}else{65});cold=[bool]$case.cold;dt=$dt;actions=$actions;frames=$frames}
 Write-Host "Exported original campfire $($case.name)"
}
$fuels=@();for($i=0;$i-lt1024;$i++){
 Setup-Campfire;$exSub.ChangeCell(0,65,0,(209-bor(3-shl14)));$result=$camp.GetType().GetMethod('AddFuel',$flags).Invoke($camp,@([int]0,[int]65,[int]0,[int]$i,[int]1))
 $fuels+=,[ordered]@{value=$i;result=$result;next=$exTerrain.GetCellValue(0,65,0);random=$rng.State;explosions=(Get-ExplosionRequests);transparent=$blocks[$i].IsTransparent;coolant=($blocks[$i]-is $game.GetType('Game.SnowBlock')-or$blocks[$i]-is $game.GetType('Game.SnowballBlock')-or$blocks[$i]-is $game.GetType('Game.IceBlock'))}
}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='CAMPFIRE24/1';assemblies=$hashes;scope='Actual SubsystemCampfireBlockBehavior Load/AddFuel/Resize/Update and terrain callbacks, real weather shaft queries, queued audio (single named sizzle content tag), no GPU/audio output';cases=$output;fuels=$fuels}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 35 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;snapshots=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;fuels=$fuels.Count}) -Depth 10))
