[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/population-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_natural_spawn_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -WithGroups -GroupLimit 1
$views=New-ObjectOf 'Game.SubsystemGameWidgets';(Read-Field $naturalProject 'm_subsystems').Add($views);Set-Field $views 'm_project' $naturalProject
Set-Field $natural 'm_subsystemViews' $views;Set-Field $natural 'm_subsystemGameInfo' $navInfo
$creator=$game.GetType('Game.DatabaseManager').GetMethod('CreateEntity',[type[]]@($entities.GetType('GameEntitySystem.Project'),[string],[bool]))
function Point2([int]$x,[int]$z){return [Activator]::CreateInstance($engine.GetType('Engine.Point2'),@($x,$z))}
function SpawnChunk([int]$x,[int]$z){return $naturalManager.GetType().GetMethod('GetOrCreateSpawnChunk',$flags).Invoke($naturalManager,@((Point2 $x $z)))}
function Add-Live($d){$e=$creator.Invoke($null,@($naturalProject,[string]$d.template,[bool]$true));$b=$e.FindComponent($game.GetType('Game.ComponentBody'),$null,$true);$b.Position=Vec3 $d.position[0] $d.position[1] $d.position[2];$e.FindComponent($game.GetType('Game.ComponentCreature'),$null,$true).ConstantSpawn=[bool]$d.constant;$naturalProject.AddEntity($e)}
function Add-Stored($d){$k=@(([int][Math]::Floor($d.position[0])-shr4),([int][Math]::Floor($d.position[2])-shr4));$c=SpawnChunk $k[0] $k[1];$s=New-ObjectOf 'Game.SpawnEntityData';$s.TemplateName=$d.template;$s.Position=Vec3 $d.position[0] $d.position[1] $d.position[2];$s.ConstantSpawn=[bool]$d.constant;$c.SpawnsData.Add($s)}
function Added-Rows {$rows=@();foreach($e in [NaturalProbe]::Added){$b=$e.FindComponent($game.GetType('Game.ComponentBody'),$null,$true);$c=$e.FindComponent($game.GetType('Game.ComponentCreature'),$null,$true);$q=$b.Rotation;$rows+=,[ordered]@{template=$e.ValuesDictionary.DatabaseObject.Name;position=(V $b.Position);rotation=@($q.X,$q.Y,$q.Z,$q.W);constant=$c.ConstantSpawn}};return ,$rows}
$contexts=@()
foreach($row in @(@(0,41,1,12,12,8),@(0,41,1,8,0,7),@(0,0,1,12,12,7),@(1,41,1,12,12,3),@(2,-20,1,12,12,7),@(0,41,0,12,12,8))){$h=[NaturalHabitat]::new();$h.shore=$row[1];$h.sky=$row[2];$h.temperature=$row[3];$h.humidity=$row[4];$h.y=65;$h.top=64;$h.under=$row[5];$h.light=if($row[0]-eq1-or$row[2]-eq0){0}else{15};$contexts+=,[ordered]@{location=[int]$row[0];habitat=$h}}
$cases=@()
foreach($context in $contexts){foreach($seed in @(0,42,9217)){foreach($option in @(@($false,2),@($true,2),@($true,3),@($true,5))){$cases+=,[ordered]@{kind='chunk';context=$context;seed=$seed;constant=$option[0];mode=$option[1];live=@();stored=@();cameras=@();radius=1}}}}
foreach($constant in @($false,$true)){foreach($mode in @(2,3)){foreach($situation in @('global-at','global-below','area-at','area-below','stored-at','stored-below','density-name')){
 $n=if($situation.StartsWith('global')){if($constant){if($mode-ge3){12}else{6}}else{26}}elseif($situation-eq'density-name'){9}else{if($constant){4}else{3}};if($situation.EndsWith('below')){$n--}
 $live=@();$stored=@();foreach($i in 1..$n){$p=if($situation.StartsWith('global')-or$situation-eq'density-name'){@(1000.,65.,1000.)}else{@(-16.,65.,-16.)};$d=[ordered]@{template=$(if($situation-eq'density-name'){'Duck'}else{'Cow_Brown'});position=$p;constant=$constant};if($situation.StartsWith('stored')){$stored+=,$d}else{$live+=,$d}}
 $cases+=,[ordered]@{kind='chunk';context=$contexts[0];seed=42;constant=$constant;mode=$mode;live=$live;stored=$stored;cameras=@();radius=1;situation=$situation}
}}}
foreach($context in $contexts){foreach($seed in @(0,1,42,9217)){$cases+=,[ordered]@{kind='random';context=$context;seed=$seed;constant=$false;mode=2;live=@();stored=@();cameras=@(@(0.5,66.5,0.5),@(1.5,66.5,1.5));radius=3}}}
foreach($n in @(51,52)){$stored=@();foreach($i in 1..$n){$stored+=,[ordered]@{template='Duck';position=@(0.5,65.,0.5);constant=$false}};$cases+=,[ordered]@{kind='random';context=$contexts[0];seed=42;constant=$false;mode=2;live=@();stored=$stored;cameras=@(@(0.5,66.5,0.5),@(160.5,66.5,160.5));radius=3;situation="stored-near-$n"}}
$results=@();$index=0
foreach($case in $cases){
 Setup-NaturalFactory $case.context.habitat $case.context.location
 if($case.radius-ne1){$groupTerrain.Dispose();$script:groupTerrain=[NaturalProbe]::GroupWorld($case.context.habitat,$case.context.location,$case.radius);Set-Property $exSub 'Terrain' $groupTerrain}
 (Read-Field $naturalManager 'm_chunks').Clear();$widgets=Read-Field $views 'm_gameWidgets';$widgets.Clear()
 foreach($p in $case.cameras){$camera=New-Blank 'Game.FppCamera';$widget=New-Blank 'Game.GameWidget';Set-Field $camera 'm_viewPosition' (Vec3 $p[0] $p[1] $p[2]);Set-Field $widget 'm_activeCamera' $camera;$widgets.Add($widget)}
 foreach($d in $case.live){Add-Live $d};foreach($d in $case.stored){Add-Stored $d};[NaturalProbe]::Added.Clear()
 $navInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),[int]$case.mode)
 $random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$case.seed));Set-Field $natural 'm_random' $random
 if($case.kind-eq'chunk'){$chunk=SpawnChunk 0 0;$natural.GetType().GetMethod('SpawnChunkCreatures',$flags).Invoke($natural,@($chunk,[int]10,[bool]$case.constant))|Out-Null}else{$natural.GetType().GetMethod('SpawnRandomCreature',$flags).Invoke($natural,@())|Out-Null}
 if([NaturalProbeLog]::Messages.Count-gt0){throw ([NaturalProbeLog]::Messages-join"`n")}
 $results+=,[ordered]@{input=$case;after=$random.State;added=(Added-Rows)};$index++;Write-Host "Original population case $index / $($cases.Count)";$groupTerrain.Dispose()
}
$doc=[ordered]@{format='POPULATION24/1';assemblies=$hashes;scope='Actual original SpawnChunkCreatures and SpawnRandomCreature, including original body counts, stored descriptor counts, area/global guards, private point selection, all actual registered suitability/spawn delegates and actual reduced-template component creation. Explicit declared uniform original terrains and camera getters. No full AI/GPU claim.';cases=$results}
$file=Join-Path $OutputDirectory 'population.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$results.Count;created=(@($results|ForEach-Object{$_.added})).Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'population-manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
