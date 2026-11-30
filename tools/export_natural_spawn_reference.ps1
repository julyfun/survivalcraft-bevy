[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/natural-spawn-reference'),[switch]$WithGroups,[int]$GroupLimit=58)
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_chase_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Behavior 'Ostrich' 42
# Restore the original material declarations, not the movement harness's quiet audio fields.
$manager.GetMethod('LoadBlocksData',$sf).Invoke($null,@([IO.File]::ReadAllText((Join-Path $root 'assets/imported/BlocksData.txt'))))|Out-Null
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location,$entities.Location,(Join-Path $PSHOME 'ref/System.Collections.dll')) -TypeDefinition ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'reference_natural_spawn.cs')))
$script:natural=New-ObjectOf 'Game.SubsystemCreatureSpawn'
Set-Field $natural 'm_project' $exSub.Project
$sky=New-Blank 'Game.SubsystemSky';$generator=[NaturalProbeGenerator]::new()
Set-Property $exSub 'TerrainContentsGenerator' $generator
Set-Field $natural 'm_subsystemTerrain' $exSub;Set-Field $natural 'm_subsystemSky' $sky;Set-Field $natural 'm_subsystemBodies' $navBodies
$natural.GetType().GetMethod('InitializeCreatureTypes',$flags).Invoke($natural,@())|Out-Null
$types=Read-Field $natural 'm_creatureTypes';$metadata=@();$calls=@()
foreach($type in $types){
 $metadata+=,[ordered]@{name=$type.Name;location=[int]$type.SpawnLocationType;random=$type.RandomSpawn;constant=$type.ConstantSpawn}
 $delegate=Read-Field $type 'SpawnSuitabilityFunction'
 $bind=[NaturalProbe].GetMethod('Bind').MakeGenericMethod(@($type.GetType()))
 $calls+=,$bind.Invoke($null,@($delegate,$type))
}
$traits=@();foreach($id in 0..1023){$b=$blocks[$id];$traits+=,[ordered]@{id=$id;collidable=$b.IsCollidable;leaves=$game.GetType('Game.LeavesBlock').IsInstanceOfType($b);water=$game.GetType('Game.WaterBlock').IsInstanceOfType($b)}}
$defaults=[ordered]@{};foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){if($v.ContainsKey('Creature')-and$v.ContainsKey('Spawn')){$defaults[$v.DatabaseObject.Name]=[ordered]@{auto_despawn=[bool]$v['Spawn']['AutoDespawn'];constant=[bool]$v['Creature']['ConstantSpawn']}}}
$inputs=[NaturalProbe]::Inputs();$raw=[NaturalProbe]::Weights($calls,$inputs,$exTerrain,$sky,$generator)
$bin=Join-Path $OutputDirectory 'weights.bin';[IO.File]::WriteAllBytes($bin,$raw)
$fs=[IO.File]::Create($bin+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$columns=[NaturalProbe]::Columns();$states=@();foreach($name in @('InvalidLight','InvalidPropagatedLight','InvalidVertices1','Valid')){$v=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),$name);$states+=,[ordered]@{name=$name;value=[int]$v;ready=([int]$v-gt[int][Enum]::Parse($game.GetType('Game.TerrainChunkState'),'InvalidPropagatedLight'))}}
$points=[NaturalProbe]::Points($natural,$exTerrain,$sky,$columns,@($states|ForEach-Object{$_.value}));$pointFile=Join-Path $OutputDirectory 'points.bin';[IO.File]::WriteAllBytes($pointFile,$points)
$fs=[IO.File]::Create($pointFile+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($points)}finally{$gz.Dispose();$fs.Dispose()}
$vectors=[NaturalProbe]::SelectionVectors();$selection=[NaturalProbe]::Select($natural,$vectors)
$groups=@()
if($WithGroups){
 . (Join-Path $PSScriptRoot 'reference_natural_factory.ps1');Initialize-NaturalFactory
 $weightBytes=[IO.File]::ReadAllBytes($bin)
 foreach($index in 0..($GroupLimit-1)){$type=$types[$index];$h=$null;foreach($i in 0..($inputs.Length-1)){if([BitConverter]::ToSingle($weightBytes,(($i*58+$index)*4))-gt0-and$inputs[$i].y-ge10-and$inputs[$i].y-le200){$h=$inputs[$i];break}};if($null-eq$h){throw "No positive group context $index"}
  foreach($seed in @(0,42)){
   Setup-NaturalFactory $h ([int]$type.SpawnLocationType);$random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed));Set-Field $natural 'm_random' $random;$before=$random.State
   $delegate=Read-Field $type 'SpawnFunction';$bind=[NaturalProbe].GetMethod('BindGroup').MakeGenericMethod(@($type.GetType()));$call=$bind.Invoke($null,@($delegate,$type));$point=[Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]0,[int]$h.y,[int]0));$count=$call.Invoke($point);if([NaturalProbeLog]::Messages.Count-gt0){throw ([NaturalProbeLog]::Messages-join"`n")}
   $added=@();foreach($e in [NaturalProbe]::Added){$b=$e.FindComponent($game.GetType('Game.ComponentBody'),$null,$true);$c=$e.FindComponent($game.GetType('Game.ComponentCreature'),$null,$true);$sp=$e.FindComponent($game.GetType('Game.ComponentSpawn'),$null,$true);$q=$b.Rotation;$added+=,[ordered]@{template=$e.ValuesDictionary.DatabaseObject.Name;position=(V $b.Position);rotation=@($q.X,$q.Y,$q.Z,$q.W);constant=$c.ConstantSpawn;duration=$sp.SpawnDuration}}
   $groups+=,[ordered]@{index=$index;seed=$seed;habitat=$h;before=$before;after=$random.State;count=$count;added=$added};$groupTerrain.Dispose()
  };Write-Host "Executed original natural group $index $($type.Name)"
 }
}
$doc=[ordered]@{format='NATURALSPAWN24/1';assemblies=$hashes;scope='Unmodified original InitializeCreatureTypes and all actual suitability delegates. Explicit Terrain shaft/material/light/sky and fixed shore-generator contexts; no method patched. WithGroups executes original per-type SpawnFunction, SpawnCreatures, SpawnCreature, CreateEntity and original Body/Spawn/Creature/Health/Locomotion/Sounds/OnFire/species-model loads using a declared downstream template subset, real CPU model assets and unused texture placeholders; EntityAdded observes creation order. No full AI, draw or GPU claim. Scheduler and production integration are separate proofs.';columns=$columns;states=$states;selection_vectors=$vectors;selection=$selection;points_sha256=(Get-FileHash $pointFile).Hash.ToLowerInvariant();groups=$groups;metadata=$metadata;traits=$traits;defaults=$defaults;inputs=$inputs;weights_sha256=(Get-FileHash $bin).Hash.ToLowerInvariant()}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 22 -Compress));$raw=[IO.File]::ReadAllBytes($file)
$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();binary_sha256=(Get-FileHash $bin).Hash.ToLowerInvariant();point_binary_sha256=(Get-FileHash $pointFile).Hash.ToLowerInvariant();columns=$columns.Length;point_cases=$points.Length/3;selections=$selection.Length;groups=$groups.Count;types=$metadata.Count;contexts=$inputs.Length;weights=$metadata.Count*$inputs.Length};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
