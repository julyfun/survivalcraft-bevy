[CmdletBinding()]
param([string]$PackageDirectory)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_vital_stats_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory (Join-Path $PSScriptRoot '../target/vital-stats-help-probe') -SetupOnly
$report=[ordered]@{scope='Actual HelpScreen constructor after real WARP widget preparation; separate from explicit help dictionary execution';assemblies=$hashes;constructor_succeeded=$false;exception=$null;message=$null;exception_chain=@()}
try {
 $null=[Activator]::CreateInstance($game.GetType('Game.HelpScreen'));$report.constructor_succeeded=$true
} catch {
 $node=$_.Exception
 while($node){$report.exception_chain+=,[ordered]@{type=$node.GetType().FullName;message=$node.Message};$node=$node.InnerException}
 $errorObject=$_.Exception.GetBaseException();$report.exception=$errorObject.GetType().FullName;$report.message=$errorObject.Message
} finally {$device2.Dispose();$native.Dispose()}
[IO.File]::WriteAllText((Join-Path $root 'validation/vital-stats-help-constructor.json'),(ConvertTo-Json -InputObject $report -Depth 10))
Write-Host (ConvertTo-Json -InputObject $report -Depth 10 -Compress)
