[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/population-update-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_population_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory
$seasons=New-ObjectOf 'Game.SubsystemSeasons';Set-Field $natural 'm_subsystemSeasons' $seasons;Set-Field $natural 'm_subsystemTime' $clock
$cases=@()
foreach($season in 0..3){foreach($time in @(1.99,2.,2.01,61.99,62.,62.01,122.)){foreach($seed in @(0,42)){$cases+=,[ordered]@{season=$season;time=$time;dt=[single]0.05;seed=$seed;living=$true;queues=$false}}}}
foreach($living in @($false,$true)){foreach($seed in @(0,42,9217)){$cases+=,[ordered]@{season=0;time=2.01;dt=[single]0.05;seed=$seed;living=$living;queues=$true}}}
$results=@();foreach($case in $cases){
 Setup-NaturalFactory $contexts[0].habitat 0;$groupTerrain.Dispose();$script:groupTerrain=[NaturalProbe]::GroupWorld($contexts[0].habitat,0,3);Set-Property $exSub 'Terrain' $groupTerrain
 (Read-Field $naturalManager 'm_chunks').Clear();$widgets=Read-Field $views 'm_gameWidgets';$widgets.Clear()
 $cameras=@();if(!$case.queues){foreach($p in @(@(.5,66.5,.5),@(1.5,66.5,1.5))){$camera=New-Blank 'Game.FppCamera';$widget=New-Blank 'Game.GameWidget';Set-Field $camera 'm_viewPosition' (Vec3 $p[0] $p[1] $p[2]);Set-Field $widget 'm_activeCamera' $camera;$widgets.Add($widget);$cameras+=,$p}}
 $new=Read-Field $natural 'm_newSpawnChunks';$spawn=Read-Field $natural 'm_spawnChunks';$new.Clear();$spawn.Clear();if($case.queues){$a=SpawnChunk 0 0;$b=SpawnChunk 1 0;$new.Add($a);$new.Add($b);$spawn.Add($a);$spawn.Add($b);$spawn.Add($a)}
 $navInfo.WorldSettings.EnvironmentBehaviorMode=[Enum]::ToObject($game.GetType('Game.EnvironmentBehaviorMode'),[int]$(if($case.living){0}else{1}));$navInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),[int]2)
 Set-Property $seasons 'Season' ([Enum]::ToObject($game.GetType('Game.Season'),[int]$case.season));Set-Field $clock 'm_gameTime' ([double]$case.time);Set-Field $clock 'm_gameTimeDelta' ([single]$case.dt)
 $random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$case.seed));Set-Field $natural 'm_random' $random
 if([single]$case.dt-le0-or$clock.GameTimeDelta-le0){throw "Positive original update delta required"}
 $natural.Update([single]$case.dt);if([NaturalProbeLog]::Messages.Count-gt0){throw ([NaturalProbeLog]::Messages-join"`n")}
 $remainingNew=@();foreach($c in $new){$remainingNew+=,@($c.Point.X,$c.Point.Y)};$remainingSpawn=@();foreach($c in $spawn){$remainingSpawn+=,@($c.Point.X,$c.Point.Y)}
 $results+=,[ordered]@{input=$case;habitat=$contexts[0].habitat;cameras=$cameras;after=$random.State;added=(Added-Rows);new=$remainingNew;spawn=$remainingSpawn};$groupTerrain.Dispose()
}
$doc=[ordered]@{format='POPULATIONUPDATE24/1';assemblies=$hashes;scope='Unmodified original SubsystemCreatureSpawn.Update. Declared input event queues, original clock fields and season property, ordinary original camera getters, actual rule/group/entity creation and original periodic clock implementation. Manager Update separately proved; no full AI/GPU claim.';cases=$results}
$file=Join-Path $OutputDirectory 'update.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$results.Count;created=(@($results|ForEach-Object{$_.added})).Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'update-manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
