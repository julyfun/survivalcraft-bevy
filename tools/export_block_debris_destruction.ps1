[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/blockdebris24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_block_debris_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Debris @{position=@(0.5,65.5,0.5);boxes=@();lights=@(0,0,0,0,0,0)}
Set-Field $blocks[0] 'Random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
$before=(Read-Field $blocks[0] 'Random').State
$exSub.DestroyCell(0,0,65,0,18,$false,$false)
$project=Read-Field $exSub 'm_project';$parts=@((Read-Field $project 'm_subsystems')|Where-Object{$_.GetType().FullName-eq'Game.SubsystemParticles'})[0]
$doc=[ordered]@{format='AIR-DESTRUCTION24/1';assemblies=$hashes;scope='Actual unmodified SubsystemTerrain.DestroyCell on an air cell, followed by real ChangeCell to water. No particle or view dependency substitutes, no method patches.';old=0;next=$exTerrain.GetCellValue(0,65,0);random_before=$before;random_after=(Read-Field $blocks[0] 'Random').State;particle_systems=(Read-Field $parts 'm_particleSystems').Count}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'destruction.json'),(ConvertTo-Json -InputObject $doc -Depth 12 -Compress))
