[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/campfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_campfire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$output=@()
foreach($data in @(0,3,15)){foreach($value in @(9,23,22,3,85,61,62,105)){foreach($kind in @('Projectile','Pickable')){foreach($removed in @($false,$true)){foreach($count in $(if($kind-eq'Pickable'){@(1,2,64)}else{@(1)})){
 Setup-Campfire;$exTerrain.SetCellValueFast(0,65,0,(209-bor($data-shl14)));$camp.OnBlockGenerated((209-bor($data-shl14)),0,65,0,$false)
 $item=New-ObjectOf "Game.$kind";$item.Value=$value;$item.ToRemove=$removed;if($kind-eq'Pickable'){$item.Count=$count}
 $cell=[Activator]::CreateInstance($game.GetType('Game.CellFace'),@([int]0,[int]65,[int]0,[int]4));$camp.OnHitByProjectile($cell,$item)
 $output+=,[ordered]@{data=$data;value=$value;kind=$kind;count=$count;removed_before=$removed;removed_after=$item.ToRemove;next=$exTerrain.GetCellValue(0,65,0);random=$rng.State;explosions=(Get-ExplosionRequests)}
}}}}}
$file=Join-Path $OutputDirectory 'impacts.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='CAMPFIREIMPACT24/1';assemblies=$hashes;scope='Unmodified OnHitByProjectile with Projectile/Pickable, pre-removed flag, whole stack count and real AddFuel';cases=$output}) -Depth 15 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'impacts-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;cases=$output.Count;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()}) -Depth 10))
Write-Host "Exported $($output.Count) original campfire impact callbacks"
