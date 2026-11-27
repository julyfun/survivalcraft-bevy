[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/miner24'),[string]$PropertiesOutput,[switch]$SetupOnly)
$minerSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_block_debris_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Setup-Miner($case){
 Setup-Debris @{position=@(.5,65.5,.5);boxes=@();lights=@(15,15,15,15,15,15)}
 $script:miner=New-ObjectOf 'Game.ComponentMiner';Set-Field $miner 'm_entity' $entity;(Read-Field $entity 'm_components').Add($miner)
 $script:minerInfo=New-ObjectOf 'Game.SubsystemGameInfo';$script:minerSettings=New-ObjectOf 'Game.WorldSettings';$minerSettings.GameMode=[Enum]::Parse($game.GetType('Game.GameMode'),$case.mode);Set-Property $minerInfo 'WorldSettings' $minerSettings
 Set-Field $miner 'm_subsystemGameInfo' $minerInfo;Set-Field $miner 'm_subsystemTime' $clock;Set-Field $miner 'm_subsystemTerrain' $exSub
 Set-Property $exSub 'SubsystemGameInfo' $minerInfo
 $script:minerParts=@((Read-Field (Read-Field $exSub 'm_project') 'm_subsystems')|Where-Object{$_.GetType().FullName-eq'Game.SubsystemParticles'})[0]
 Set-Field $exSub 'm_subsystemParticles' $minerParts;Set-Field $exSub 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $picks=New-ObjectOf 'Game.SubsystemPickables';Set-Field $picks 'm_subsystemGameInfo' $minerInfo;Set-Field $exSub 'm_subsystemPickables' $picks
 $materials=New-ObjectOf 'Game.SubsystemSoundMaterials';Set-Field $materials 'm_subsystemTerrain' $exSub;Set-Field $materials 'm_impactsSoundsValuesDictionary' ([Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary')));Set-Field $miner 'm_subsystemSoundMaterials' $materials
 $creature=New-Blank 'Game.ComponentCreature';Set-Property $miner 'ComponentCreature' $creature
 $script:minerPlayer=New-Blank 'Game.ComponentPlayer';Set-Field $minerPlayer 'm_entity' $entity;(Read-Field $entity 'm_components').Add($minerPlayer)
 $input=New-ObjectOf 'Game.ComponentInput';Set-Property $input 'IsControlledByTouch' ([bool]$case.touch);Set-Property $minerPlayer 'ComponentInput' $input
 $script:minerLevel=New-Blank 'Game.ComponentLevel';Set-Property $minerLevel 'StrengthFactor' ([single]1);Set-Property $minerPlayer 'ComponentLevel' $minerLevel
 $pd=New-Blank 'Game.PlayerData';$pd.Level=[single]100;Set-Property $minerPlayer 'PlayerData' $pd;Set-Property $miner 'ComponentPlayer' $minerPlayer
 $script:minerInventory=New-ObjectOf 'Game.ComponentInventory';Set-Field $minerInventory 'm_entity' $entity;(Read-Field $entity 'm_components').Add($minerInventory)
 $slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic);$slots=Read-Field $minerInventory 'm_slots';foreach($n in 0..2){$slots.Add([Activator]::CreateInstance($slotType))};if($case.tool){$minerInventory.AddSlotItems(0,[int]$case.tool,1)};Set-Property $miner 'Inventory' $minerInventory
}
function Miner-Hit([int]$x=0,[int]$y=65,[int]$z=0,[int]$face=0){
 $result=[Activator]::CreateInstance($game.GetType('Game.TerrainRaycastResult'));$result.CellFace=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@($x,$y,$z,$face));$result.Distance=[single]2
 $result.Ray=[Activator]::CreateInstance($engine.GetType('Engine.Ray3'),@((Vec3 ($x+.5) ($y+.5) ($z+3)),(Vec3 0 0 -1)));$result.Value=$exTerrain.GetCellValue($x,$y,$z)
 return $result
}
if($minerSetupOnly){return}
$timeType=$engine.GetType('Engine.Time');$cases=@(
 @{name='glass-bare-30hz';mode='Challenging';value=15;ticks=125},
 @{name='dirt-survival';mode='Survival';value=2;ticks=80},
 @{name='iron-pick';mode='Challenging';value=3;tool=38;ticks=180},
 @{name='oak-axe';mode='Challenging';value=9;tool=29;ticks=100},
 @{name='unbreakable';mode='Challenging';value=1;ticks=100},
 @{name='strict-half-and-one';mode='Challenging';value=15;dt=.125;ticks=35},
 @{name='large-delta-wrap';mode='Challenging';value=15;dt=.6;ticks=10},
 @{name='zero-delta';mode='Challenging';value=15;dt=0;ticks=12},
 @{name='release-and-resume';mode='Challenging';value=15;release=@(20,25);ticks=130},
 @{name='one-frame-release';mode='Challenging';value=15;release=@(20,20);ticks=120},
 @{name='switch-cell';mode='Challenging';value=15;switch=20;ticks=130},
 @{name='change-face-same-cell';mode='Challenging';value=15;face=20;ticks=125},
 @{name='poke-restart';mode='Challenging';value=15;poke=8;restart=$true;ticks=125},
 @{name='poke-continue';mode='Challenging';value=15;poke=8;restart=$false;ticks=125},
 @{name='creative-mouse';mode='Creative';value=15;ticks=35},
 @{name='creative-touch';mode='Creative';touch=$true;value=15;ticks=35},
 @{name='creative-touch-default-speed';mode='Creative';touch=$true;value=15;creative_time=0.2;ticks=35},
 @{name='creative-unbreakable';mode='Creative';value=1;ticks=20},
 @{name='idle-forced-poke';mode='Challenging';value=15;idle=$true;poke=1;restart=$true;ticks=20}
)
$output=@()
foreach($case in $cases){
 Setup-Miner $case
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]42)
 $creativeTime=if($case.ContainsKey('creative_time')){[single]$case.creative_time}else{[single]0.1}
 $game.GetType('Game.SettingsManager').GetProperty('CreativeDigTime',$sf).SetValue($null,$creativeTime)
 $exTerrain.SetCellValueFast(0,65,0,[int]$case.value);$exTerrain.SetCellValueFast(1,65,0,[int]$case.value)
 $frames=@();$elapsed=[double]0;$dt=if($case.ContainsKey('dt')){[single]$case.dt}else{[single](1./30.)};$lastSystems=0;$digging=$true
 for($tick=1;$tick-le$case.ticks;$tick++){
  $elapsed += [double]$dt;Set-Field $clock 'm_gameTime' $elapsed;Set-Field $clock 'm_gameTimeDelta' $dt;$timeType.GetProperty('FrameIndex',$sf).SetValue($null,[int]$tick)
  $miner.Update($dt)
  $poke=($tick-eq$case.poke);if($poke){$miner.Poke([bool]$case.restart)}
  $x=if($case.switch-and$tick-ge$case.switch){1}else{0};$face=if($case.face-and$tick-ge$case.face){1}else{0}
  $doDig=$digging-and!$case.idle-and!($case.release-and$tick-ge$case.release[0]-and$tick-le$case.release[1]);$hit=Miner-Hit $x 65 0 $face
  $result=$false;if($doDig){$result=$miner.Dig($hit)};if($result){$digging=$false}
  $systems=@((Read-Field $minerParts 'm_particleSystems').Keys);$created=@();if($systems.Count-gt$lastSystems){$created=@($systems|Select-Object -Skip $lastSystems|ForEach-Object{(Read-Field $_ 'm_particles').Length})};$lastSystems=$systems.Count
  $frames+=,[ordered]@{tick=$tick;time=$elapsed;dt=$dt;dig=$doDig;poke=$poke;restart=[bool]$case.restart;target=@($x,65,0);face=$face;hit_point=(V ($hit.HitPoint([single]0.1)));phase=$miner.PokingPhase;last_phase=(Read-Field $miner 'm_lastPokingPhase');progress=$miner.DigProgress;raw_progress=(Read-Field $miner 'm_digProgress');dig_time=$miner.DigTime;start=(Read-Field $miner 'm_digStartTime');last_frame=(Read-Field $miner 'm_lastDigFrameIndex');cell=$(if($miner.DigCellFace){@($miner.DigCellFace.X,$miner.DigCellFace.Y,$miner.DigCellFace.Z)}else{$null});result=$result;value=$exTerrain.GetCellValue($x,65,0);created_counts=$created;tool_value=$minerInventory.GetSlotValue(0);tool_count=$minerInventory.GetSlotCount(0)}
 }
 $output+=,[ordered]@{name=$case.name;mode=$case.mode;touch=[bool]$case.touch;initial_value=[int]$case.value;initial_tool=[int]$case.tool;creative_time=$creativeTime;strength=[single]1;frames=$frames}
 Write-Host "Exported actual miner $($case.name) $($frames.Count) frames"
}
$profiles=@();for($id=0;$id-lt1024;$id++){if($blocks[$id].BlockIndex-ne$id){continue};$b=$blocks[$id];$profiles+=,[ordered]@{id=$id;method=[int]$b.DigMethod;resilience=$(if([single]::IsPositiveInfinity($b.DigResilience)){$null}else{$b.DigResilience});power=@($b.ShovelPower,$b.QuarryPower,$b.HackPower);level=$b.PlayerLevelRequired}}
$properties=[ordered]@{format='MINER-PROPERTIES24/1';assemblies=$hashes;blocks=$profiles}
if(!$PropertiesOutput){$PropertiesOutput=Join-Path $root 'src/data/miner24.json'}
[IO.File]::WriteAllText($PropertiesOutput,(ConvertTo-Json -InputObject $properties -Depth 12 -Compress))
$doc=[ordered]@{format='MINER24/1';assemblies=$hashes;scope='Unmodified ComponentMiner.Update/Dig/Poke, actual terrain destruction and fragment constructors. Controlled initialized dependencies; impact sound dictionary empty, terrain view list empty (completed-break particles separately covered in blockdebris24), AutoInteractRate zero, no method patches. Miner.Update before Dig is explicit deterministic tie order. Challenging cases avoid unrelated hint UI; Survival dirt remains below hint threshold.';cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='MINER24/1';assemblies=$hashes;cases=$cases.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;profiles=$profiles.Count;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
