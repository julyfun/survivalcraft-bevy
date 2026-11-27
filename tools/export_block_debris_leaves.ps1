[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/blockdebris24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_lightning_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$output=@();$leaves=$game.GetType('Game.LeavesBlock')
foreach($leaf in @(12,13,14,225,256,263)){foreach($manual in @($false,$true)){
 Setup-Lightning @{seed=42;time=2;last=0;listeners=,@(0.5,66,0.5);bodies=@();cells=,@(1,66,1,$leaf)}
 $lightSky.MakeLightningStrike((Vec3 0.5 65 0.5),[bool]$manual)
 $output+=,[ordered]@{leaf=$leaf;source_leaf_type=$leaves.IsAssignableFrom($blocks[$leaf].GetType());manual=$manual;random_after=$lightRandom.State;explosions=(Get-ExplosionRequests)}
}}
$doc=[ordered]@{format='LEAF-LIGHTNING24/1';assemblies=$hashes;scope='Actual unchanged MakeLightningStrike with all six original LeavesBlock descendants, including Mimosa 256 omitted from the earlier five-kind fixture. Controlled static neighbors, listener and empty body grid.';cases=$output}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'leaves.json'),(ConvertTo-Json -InputObject $doc -Depth 14 -Compress))
