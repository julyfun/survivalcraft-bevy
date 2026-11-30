[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/spawn-manager-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_natural_spawn_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -WithGroups -GroupLimit 1
foreach($e in @($naturalProject.Entities)){$naturalProject.RemoveEntity($e,$false)}
$views=New-ObjectOf 'Game.SubsystemGameWidgets';$players=New-ObjectOf 'Game.SubsystemPlayers';foreach($s in @($views,$players)){(Read-Field $naturalProject 'm_subsystems').Add($s);Set-Field $s 'm_project' $naturalProject}
Set-Field $naturalManager 'm_subsystemViews' $views;Set-Field $naturalManager 'm_subsystemPlayers' $players
$camera=New-Blank 'Game.FppCamera';$widget=New-Blank 'Game.GameWidget';Set-Field $widget 'm_activeCamera' $camera;(Read-Field $views 'm_gameWidgets').Add($widget)
$visitorBody=New-ObjectOf 'Game.ComponentBody';$visitor=New-Blank 'Game.ComponentPlayer';Set-Property $visitor 'ComponentBody' $visitorBody;(Read-Field $players 'm_componentPlayers').Add($visitor);$visitorData=New-Blank 'Game.PlayerData';Set-Property $visitorData 'ComponentPlayer' $visitor;(Read-Field $players 'm_playersData').Add($visitorData)
$scene=[NaturalHabitat]::new();$scene.shore=41;$scene.sky=1;$scene.temperature=12;$scene.humidity=12;$scene.y=65;$scene.top=64;$scene.under=8;$scene.light=15
Setup-NaturalFactory $scene 0
foreach($x in -5..5){foreach($z in -5..5){$c=$groupTerrain.GetChunkAtCoords($x,$z);if($null-eq$c){$c=$groupTerrain.AllocateChunk($x,$z)};$c.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}}
$groupTerrain.GetChunkAtCoords(0,0).State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'InvalidPropagatedLight')
$random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $naturalManager 'm_random' $random

function Point2([int]$x,[int]$z){return [Activator]::CreateInstance($engine.GetType('Engine.Point2'),@($x,$z))}
foreach($entry in @(@(20,20,-76699.),@(21,21,-76699.00001),@(22,22,$null))){$c=$naturalManager.GetType().GetMethod('GetOrCreateSpawnChunk',$flags).Invoke($naturalManager,@((Point2 $entry[0] $entry[1])));$c.LastVisitedTime=$entry[2]}

function Snapshot-Manager {
 $chunks=@();foreach($c in (Read-Field $naturalManager 'm_chunks').Values){$stored=@();foreach($d in $c.SpawnsData){$stored+=,[ordered]@{template=$d.TemplateName;position=(V $d.Position);constant=$d.ConstantSpawn}};$csv=$naturalManager.GetType().GetMethod('SaveSpawnsData',$flags).Invoke($naturalManager,(,$c.SpawnsData));$chunks+=,[ordered]@{key=@($c.Point.X,$c.Point.Y);spawned=$c.IsSpawned;visited=$c.LastVisitedTime;stored=$stored;data=$csv}}
 $live=@();foreach($sp in (Read-Field $naturalManager 'm_spawns').Keys){$live+=,[ordered]@{template=$sp.Entity.ValuesDictionary.DatabaseObject.Name;position=(V $sp.ComponentFrame.Position);constant=$sp.ComponentCreature.ConstantSpawn;despawn=$sp.DespawnTime}}
 return [ordered]@{next=@((Read-Field $naturalManager 'm_nextDiscardOldChunksTime'),(Read-Field $naturalManager 'm_nextVisitedTime'),(Read-Field $naturalManager 'm_nextChunkSpawnTime'),(Read-Field $naturalManager 'm_nextDespawnTime'));chunks=$chunks;live=$live;random=$random.State}
}
Set-Property $navInfo 'TotalElapsedGameTime' ([double]100)
$creator=$game.GetType('Game.DatabaseManager').GetMethod('CreateEntity',[type[]]@($entities.GetType('GameEntitySystem.Project'),[string],[bool]))
foreach($row in @(@([single]60.5,$false),@([single]60.500004,$true))){$e=$creator.Invoke($null,@($naturalProject,[string]'Cow_Brown',[bool]$true));$b=$e.FindComponent($game.GetType('Game.ComponentBody'),$null,$true);$b.Position=Vec3 $row[0] 65 0.5;$c=$e.FindComponent($game.GetType('Game.ComponentCreature'),$null,$true);$c.ConstantSpawn=[bool]$row[1];$naturalProject.AddEntity($e)}
[NaturalProbe]::ObserveChunks($naturalManager)
$frames=@();$previous=[double]0
foreach($time in @([double]0,.999,1,1.01,2.999,3,4.999,5,6,7,9,12,14,61,76862)){
 $position=if($time-ge9){56.5}else{0.5};Set-Field $camera 'm_viewPosition' (Vec3 $position 66.5 0.5);$visitorBody.Position=Vec3 $position 65 0.5
 $widgets=Read-Field $views 'm_gameWidgets';$widgets.Clear();if($time-lt12){$widgets.Add($widget);if($time-ge5-and$time-lt9){$widgets.Add($widget)}}
 if($time-ge5){$groupTerrain.GetChunkAtCoords(0,0).State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'Valid')}
 Set-Field $clock 'm_gameTime' ([double]$time);$dt=[single]($time-$previous);Set-Field $clock 'm_gameTimeDelta' $dt;Set-Property $navInfo 'TotalElapsedGameTime' ([double](100.+$time))
 foreach($sp in @((Read-Field $naturalManager 'm_spawns').Keys)){$sp.Update($dt)}
 [NaturalProbe]::ChunkEvents.Clear();$naturalManager.Update($dt)
 $cameraPoints=@();if($time-lt12){$cameraPoints+=,@($position,66.5,0.5);if($time-ge5-and$time-lt9){$cameraPoints+=,@($position,66.5,0.5)}}
 $frames+=,[ordered]@{time=$time;age=(100.+$time);cameras=$cameraPoints;players=(,@($position,65,0.5));events=[NaturalProbe]::ChunkEvents.ToArray();state=(Snapshot-Manager)};$previous=$time
}
$parses=@();foreach($text in @('','Cow_Brown,0.05,65.15,-0.05,True;','Duck,1,2,3;','Duck,,1,2,3,false;;','bad;','Duck,1,2,3,maybe;')){
 $listType=[Collections.Generic.List``1].MakeGenericType($game.GetType('Game.SpawnEntityData'));$list=[Activator]::CreateInstance($listType);$parseError=$null
 try{$naturalManager.GetType().GetMethod('LoadSpawnsData',$flags).Invoke($naturalManager,@([string]$text,$list))|Out-Null}catch{$parseError=$_.Exception.GetBaseException().GetType().FullName}
 $out=@();foreach($d in $list){$out+=,[ordered]@{template=$d.TemplateName;position=(V $d.Position);constant=$d.ConstantSpawn}};$encoded=$naturalManager.GetType().GetMethod('SaveSpawnsData',$flags).Invoke($naturalManager,(,$list));$parses+=,[ordered]@{text=$text;error=$parseError;decoded=$out;encoded=$encoded}
}
$doc=[ordered]@{format='SPAWNMANAGER24/1';assemblies=$hashes;scope='Original SubsystemSpawn.Update/Discard/Visit/SpawnChunks/DespawnChunks/SpawnEntity, original ComponentSpawn.Update and original save-string codecs. Explicit original terrain readiness, declared camera getters and visitor body positions; downstream entity template subset as in natural group probes. Creature population Update is not invoked in this manager-only proof.';seed=42;frames=$frames;parses=$parses}
$file=Join-Path $OutputDirectory 'manager.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();frames=$frames.Count;parse_cases=$parses.Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manager-manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
