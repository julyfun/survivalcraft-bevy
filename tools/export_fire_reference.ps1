[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/fire24'),[switch]$SetupOnly)
$ErrorActionPreference='Stop'
$fireSetupOnly=$SetupOnly
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
function Point($a){[Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]$a[0],[int]$a[1],[int]$a[2]))}
function Setup-Fire {
 Initialize-ReferenceExplosions
 $script:fire=$exFire;$script:time=New-Blank 'Game.SubsystemTime'
 $project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'))
 $subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 $views=New-ObjectOf 'Game.SubsystemGameWidgets';$particles=New-ObjectOf 'Game.SubsystemParticles';$ambient=New-ObjectOf 'Game.SubsystemAmbientSounds'
 foreach($s in @($exSub,$time,$views,$particles,$exAudio,$ambient)){$subs.Add($s);Set-Field $s 'm_project' $project}
 Set-Field $project 'm_subsystems' $subs;Set-Field $fire 'm_project' $project
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'))
 $fire.GetType().GetMethod('Load',$flags).Invoke($fire,(,$values))|Out-Null
 $one=[Array]::CreateInstance($game.GetType('Game.SubsystemBlockBehavior'),1);$one[0]=$fire
 (Read-Field $exBehaviors 'm_blockBehaviorsByContents')[104]=$one
 Set-Field $fire 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 for($x=-1;$x-le1;$x++){for($z=-1;$z-le1;$z++){$null=$exTerrain.AllocateChunk($x,$z)}}
 $script:tracked=[Collections.Generic.HashSet[string]]::new()
 $script:elapsed=[double]0
}
function Track-Writes {foreach($p in (Read-Field $exSub 'm_modifiedCells').Keys){$null=$tracked.Add("$($p.X),$($p.Y),$($p.Z)")}}
function Write-Cell($p,$v){$exSub.ChangeCell([int]$p[0],[int]$p[1],[int]$p[2],[int]$v);$null=$tracked.Add(($p-join','))}
function Snapshot-Fire($tick){
 $fires=@();foreach($f in (Read-Field $fire 'm_fireData').Values){$fires+=,[ordered]@{point=@($f.Point.X,$f.Point.Y,$f.Point.Z);times=@($f.Time0,$f.Time1,$f.Time2,$f.Time3,$f.Time5);expand=$f.FireExpandability}}
 $burn=@();foreach($p in (Read-Field $fire 'm_toBurnAway').GetEnumerator()){$burn+=,@($p.Key.X,$p.Key.Y,$p.Key.Z,$p.Value)}
 $expand=@();foreach($p in (Read-Field $fire 'm_toExpand').GetEnumerator()){$expand+=,@($p.Key.X,$p.Key.Y,$p.Key.Z,$p.Value)}
 $copy=Read-Field $fire 'm_firePointsCopy';$points=@();for($i=0;$i-lt$copy.Count;$i++){$p=$copy.Array[$i];$points+=,@($p.X,$p.Y,$p.Z)}
 $cells=@();foreach($k in ($tracked|Sort-Object)){$p=$k.Split(',');$v=$exTerrain.GetCellValue([int]$p[0],[int]$p[1],[int]$p[2]);if($v-ne0){$cells+=,@([int]$p[0],[int]$p[1],[int]$p[2],$v)}}
 return [ordered]@{tick=$tick;time=$elapsed;fires=$fires;burn=$burn;expand=$expand;copy=$points;index=(Read-Field $fire 'm_copyIndex');remainder=(Read-Field $fire 'm_remainderToScan');last_time=(Read-Field $fire 'm_lastScanTime');last_duration=(Read-Field $fire 'm_lastScanDuration');random=(Read-Field $fire 'm_random').State;cells=$cells}
}
if($fireSetupOnly){return}
$cases=@(
 @{name='empty';ticks=160;boxes=@();actions=@()},
 @{name='wood_normal';ticks=2400;boxes=,@(0,65,0,0,65,0,9);actions=,@{tick=0;kind='ignite';point=@(0,65,0);expand=1}},
 @{name='wood_weak';ticks=2400;boxes=,@(0,65,0,0,65,0,9);actions=,@{tick=0;kind='ignite';point=@(0,65,0);expand=.2}},
 @{name='wood_faces';ticks=1800;boxes=@(@(0,65,0,0,65,0,9),@(1,66,1,1,66,1,9),@(0,66,1,0,66,1,9));actions=,@{tick=0;kind='ignite';point=@(0,65,0);expand=1}},
 @{name='floor_burning';ticks=2400;boxes=,@(-1,64,-1,1,64,1,9);actions=,@{tick=0;kind='ignite';point=@(0,64,0);expand=1}},
 @{name='wood_leaves';ticks=1800;boxes=@(@(0,65,0,0,65,0,9),@(1,65,0,2,66,0,12));actions=,@{tick=0;kind='ignite';point=@(0,65,0);expand=1}},
 @{name='six_burnable_faces';ticks=600;boxes=@(@(0,65,1,0,65,1,9),@(1,65,0,1,65,0,9),@(0,65,-1,0,65,-1,9),@(-1,65,0,-1,65,0,9),@(0,64,0,0,64,0,9));actions=,@{tick=0;kind='write';point=@(0,65,0);value=(104-bor(15-shl14))}},
 @{name='snow_and_water';ticks=900;boxes=@(@(0,65,0,0,65,0,9),@(0,65,1,0,65,1,61),@(1,65,0,1,65,0,18));actions=,@{tick=0;kind='ignite';point=@(0,65,0);expand=1}},
 @{name='repeat_ignition';ticks=700;boxes=,@(0,65,0,0,65,0,9);actions=@(@{tick=0;kind='ignite';point=@(0,65,0);expand=.6},@{tick=65;kind='ignite';point=@(0,65,0);expand=1})},
 @{name='replace_fuel_neighbor';ticks=1200;boxes=,@(0,65,0,0,65,0,9);actions=@(@{tick=0;kind='ignite';point=@(0,65,0);expand=1},@{tick=140;kind='write';point=@(0,65,0);value=12},@{tick=440;kind='write';point=@(0,65,0);value=3})},
 @{name='remove_readd_reuses_dictionary_slot';ticks=500;boxes=@(@(0,65,0,0,65,0,9),@(4,65,0,4,65,0,9));actions=@(@{tick=0;kind='ignite';point=@(0,65,0);expand=1},@{tick=1;kind='ignite';point=@(4,65,0);expand=.5},@{tick=40;kind='write';point=@(0,65,1);value=0},@{tick=45;kind='ignite';point=@(0,65,0);expand=.8})},
 @{name='large_dt_scan_cap';ticks=20;dt=2.;boxes=,@(-2,65,-2,2,65,2,9);actions=,@{tick=0;kind='ignite';point=@(0,65,0);expand=1}}
)
$many=@();for($x=-8;$x-le7;$x++){for($z=-8;$z-le7;$z++){$many+=@{tick=0;kind='write';point=@($x,66,$z);value=104}}}
$many+=@{tick=1;kind='write';point=@(10,64,10);value=1}
$cases+=@{name='256_fires_scan_cap_50';ticks=20;dt=2.;boxes=,@(-8,65,-8,7,65,7,9);actions=$many}
$output=@();$probabilities=$null
foreach($case in $cases){
 Setup-Fire
 if(!$probabilities){$probabilities=@();foreach($p in (Read-Field $fire 'm_expansionProbabilities').GetEnumerator()){$probabilities+=,@($p.Key.X,$p.Key.Y,$p.Key.Z,$p.Value)}}
 foreach($b in $case.boxes){for($x=$b[0];$x-le$b[3];$x++){for($y=$b[1];$y-le$b[4];$y++){for($z=$b[2];$z-le$b[5];$z++){$exTerrain.SetCellValueFast($x,$y,$z,[int]$b[6]);$null=$tracked.Add("$x,$y,$z")}}}}
 $dt=if($case.ContainsKey('dt')){[single]$case.dt}else{[single](1./30.)};$frames=@()
 for($tick=0;$tick-le$case.ticks;$tick++){
  foreach($a in $case.actions|Where-Object{$_.tick-eq$tick}){
   if($a.kind-eq'ignite'){$null=$fire.SetCellOnFire([int]$a.point[0],[int]$a.point[1],[int]$a.point[2],[single]$a.expand)}
   elseif($a.kind-eq'write'){Write-Cell $a.point $a.value}
  }
  if($tick-gt0){$elapsed += [double]$dt;Set-Field $time 'm_gameTime' $elapsed;Set-Field $time 'm_gameTimeDelta' $dt;$fire.Update($dt)}
  Track-Writes;$exSub.ProcessModifiedCells();Track-Writes
  if($tick%10-eq0-or$tick-eq$case.ticks-or($case.actions.tick-contains$tick)){$frames+=,(Snapshot-Fire $tick)}
 }
 $actions=@();foreach($a in $case.actions){$entry=[ordered]@{tick=$a.tick;kind=$a.kind;point=$a.point};if($a.ContainsKey('expand')){$entry['expand']=$a.expand};if($a.ContainsKey('value')){$entry['value']=$a.value};$actions+=,$entry}
 $output+=,[ordered]@{name=$case.name;ticks=$case.ticks;dt=$dt;boxes=$case.boxes;actions=$actions;frames=$frames}
 Write-Host "Exported original fire $($case.name): $($frames.Count) snapshots"
}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$result=[ordered]@{format='FIRE24/1';version='2.4.40.8';assemblies=$hashes;scope='Actual Load, SetCellOnFire, Update, Terrain.ChangeCell/ProcessModifiedCells with actual fire callbacks; no views/listeners so no physical audio/particle output';probabilities=$probabilities;cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $result -Depth 40 -Compress))
$bytes=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($bytes);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='FIRE24/1';version='2.4.40.8';sha256=(Get-FileHash $file).Hash.ToLowerInvariant();assemblies=$hashes;cases=$cases.Count;snapshots=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;ticks=($cases|ForEach-Object{$_.ticks}|Measure-Object -Sum).Sum}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
