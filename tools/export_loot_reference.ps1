[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/death24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_health_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$manager=$game.GetType('Game.DatabaseManager');$lootType=$game.GetType('Game.ComponentLoot');$parse=$lootType.GetMethod('ParseLootList')
$profiles=[ordered]@{};$templates=[ordered]@{}
foreach($entityVd in ($manager.GetProperty('EntitiesValuesDictionaries').GetValue($null)|Sort-Object {$_.DatabaseObject.Name})){
 if(!$entityVd.ContainsKey('Loot')){continue};$vd=$entityVd['Loot'];if($vd['Class']-ne'Game.ComponentLoot'){continue}
 $lists=@();foreach($name in @('Loot','LootOnFire')){
  $list=$parse.Invoke($null,(,$vd[$name]));$lists+=,@($list|ForEach-Object{[ordered]@{value=$_.Value;min=$_.MinCount;max=$_.MaxCount;probability=$_.Probability}})
 }
 $name=$entityVd.DatabaseObject.Name;$profiles[$name]=[ordered]@{normal=$lists[0];burning=$lists[1]};$templates[$name]=$entityVd
}
Setup-Health @{template='Cow';health=1}
Set-Property $hc 'ComponentHealth' $h
$project=Read-Field $clothingPicks 'm_project';$entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $entity 'm_project' $project
$components=[Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType);Set-Field $entity 'm_components' $components
foreach($component in @($hc,$h,$healthFire)){$components.Add($component);Set-Field $component 'm_entity' $entity}
$loot=New-ObjectOf 'Game.ComponentLoot';$components.Add($loot);Set-Field $loot 'm_entity' $entity
$load=$lootType.GetMethod('Load',$flags);$saveMethod=$lootType.GetMethod('Save',$flags)
$traces=[Collections.Generic.List[object]]::new()
foreach($name in $profiles.Keys){foreach($burning in @($false,$true)){foreach($seed in @(0,1,42,9217)){
 $vd=$templates[$name]['Loot'];$load.Invoke($loot,@($vd,$null))|Out-Null
 Set-Field $loot 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed)))
 (Read-Field $clothingPicks 'm_pickables').Clear();Set-Field $clothingPicks 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 $box=$templates[$name]['Body']['BoxSize'];Set-Property $clothingBody 'BoxSize' $box;$clothingBody.Position=Vec3 .5 65 .5
 $corpse=[single]$templates[$name]['Health']['CorpseDuration'];Set-Property $h 'CorpseDuration' $corpse
 $frames=@();$at=100+[double]$corpse
 foreach($frame in @(@{time=0;death=$null},@{time=($at-.000001);death=100},@{time=$at;death=100},@{time=($at+1);death=100})){
  Set-Property $h 'DeathTime' $(if($null-eq$frame.death){$null}else{[double]$frame.death});Set-Property $clothingInfo 'TotalElapsedGameTime' ([double]$frame.time);Set-Field $healthFire 'm_fireDuration' ([single][int]$burning)
  $loot.Update([single](1./30.))
  $items=@($clothingPicks.Pickables|ForEach-Object{[ordered]@{value=$_.Value;count=$_.Count;position=@($_.Position.X,$_.Position.Y,$_.Position.Z);velocity=@($_.Velocity.X,$_.Velocity.Y,$_.Velocity.Z)}})
  $frames+=,[ordered]@{time=$frame.time;death=$frame.death;dropped=(Read-Field $loot 'm_lootDropped');random=(Read-Field $loot 'm_random').State;items=$items}
 }
 $saved=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$saveMethod.Invoke($loot,@($saved,$null))|Out-Null
 $reloadVd=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$reloadVd.PopulateFromDatabaseObject($vd.DatabaseObject);$reloadVd.ApplyOverrides($saved)
 $reload=New-ObjectOf 'Game.ComponentLoot';Set-Field $reload 'm_entity' $entity;$load.Invoke($reload,@($reloadVd,$null))|Out-Null
 $before=$clothingPicks.Pickables.Count;Set-Property $clothingInfo 'TotalElapsedGameTime' ([double]10000);$reload.Update([single]0.1)
 $traces.Add([ordered]@{template=$name;seed=$seed;burning=$burning;corpse=$corpse;frames=$frames;reloaded_dropped=(Read-Field $reload 'm_lootDropped');extra_after_reload=($clothingPicks.Pickables.Count-$before)})
}};Write-Host "Executed original inherited Loot $name"}
$doc=[ordered]@{format='LOOT24/1';assemblies=$hashes;scope='Actual DatabaseManager resolved inherited ValuesDictionary and ParseLootList; actual ComponentLoot.Load/Update/Save and fresh Load after drop, actual AddPickable defaults (pickable RNG seed42). Explicit body/time/fire contexts; no health/death/controller progression or original global RNG call-order claim.';profiles=$profiles;traces=$traces}
$file=Join-Path $OutputDirectory 'loot.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$dataFile=Join-Path $root 'src/data/loot24.json';$dataText=ConvertTo-Json -InputObject ([ordered]@{format='LOOT-PROFILES24/1';assemblies=$hashes;profiles=$profiles}) -Depth 15 -Compress
if(!(Test-Path $dataFile)-or[IO.File]::ReadAllText($dataFile)-cne$dataText){[IO.File]::WriteAllText($dataFile,$dataText)}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'loot-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;cases=$traces.Count;frames=4*$traces.Count}) -Depth 6))
