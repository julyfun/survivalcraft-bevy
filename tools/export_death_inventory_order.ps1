[CmdletBinding()]
param([string]$OutputDirectory)
$ErrorActionPreference='Stop'
trap { Write-Host $_.ScriptStackTrace; Write-Host $_.Exception.GetBaseException().ToString(); throw }
if(!$OutputDirectory){$OutputDirectory=Join-Path $PSScriptRoot '../target/death-inventory-order'}
. (Join-Path $PSScriptRoot 'reference_world_browser_bootstrap.ps1')
$database=$game.GetType('Game.DatabaseManager');$database.GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$projectType=$entities.GetType('GameEntitySystem.Project');$entityType=$entities.GetType('GameEntitySystem.Entity')
$project=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($projectType)
Set-Field $project 'm_gameDatabase' ($database.GetProperty('GameDatabase',$sf).GetValue($null))
$ctor=$entityType.GetConstructors($flags)|Where-Object{$_.GetParameters().Count-eq2}|Select-Object -First 1
$inventoryType=$game.GetType('Game.IInventory');$find=$entityType.GetMethod('FindComponents').MakeGenericMethod($inventoryType)
$cases=@()
foreach($template in 'MalePlayer','FemalePlayer'){
 $values=$database.GetMethod('FindEntityValuesDictionary').Invoke($null,@($template,$true))
 $entity=$ctor.Invoke(@($project,$values))
 $order=@();foreach($component in $find.Invoke($entity,@())){$order += $component.GetType().FullName}
 $cases += ,[ordered]@{template=$template;inventory_order=$order;all_components=@($entity.Components|ForEach-Object{$_.GetType().FullName})}
}
$doc=[ordered]@{format='DEATH-INVENTORY-ORDER24/1';assemblies=$hashes;scope='Actual inherited DatabaseManager templates, original Entity constructor component creation/sort and FindComponents<IInventory>. Components are constructed, not loaded; no full entity/world Load claimed.';cases=$cases}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $doc -Depth 12 -Compress),[Text.UTF8Encoding]::new($false))
Write-Host "Executed original entity constructor and inventory enumeration for $($cases.Count) templates."
