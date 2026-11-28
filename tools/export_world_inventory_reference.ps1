[CmdletBinding()]
param([string]$OutputDirectory)
$ErrorActionPreference='Stop'
if(!$OutputDirectory){$OutputDirectory=Join-Path $PSScriptRoot '../target/world-inventory-reference'}
. (Join-Path $PSScriptRoot 'reference_world_browser_bootstrap.ps1')
$game.GetType('Game.DatabaseManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$cases=@()
foreach($template in @('MalePlayer','FemalePlayer')){
 $values=$game.GetType('Game.DatabaseManager').GetMethod('FindEntityValuesDictionary').Invoke($null,@($template,$true))
 $cases+=,[ordered]@{
  template=$template
  components=@($values.Keys|Sort-Object)
  inventory_fields=@($values['Inventory'].Keys|Sort-Object)
  creative_inventory_fields=@($values['CreativeInventory'].Keys|Sort-Object)
  inventory_slots=$values['Inventory']['SlotsCount']
  inventory_active=$values['Inventory']['ActiveSlotIndex']
  creative_open_slots=$values['CreativeInventory']['OpenSlotsCount']
  creative_active=$values['CreativeInventory']['ActiveSlotIndex']
 }
}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$doc=[ordered]@{format='WORLD-INVENTORY24/1';assemblies=$hashes;scope='Actual original DatabaseManager.Initialize and inherited FindEntityValuesDictionary for both player templates. Read-only component defaults; no live inventory switching or persistence roundtrip claim.';cases=$cases}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),($doc|ConvertTo-Json -Depth 12 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
Write-Host "Captured $($cases.Count) original player template inventory families."
