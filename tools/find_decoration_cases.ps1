# Search the original assembly for actual rare decorations, not just RNG eligibility.
[CmdletBinding()]
param([int]$SearchSeed = 9217, [int]$Extent = 128, [int[]]$WantedIds = @(127,131,244,189,87,86,258,14))
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'export_terrain_reference.ps1') -Seeds @($SearchSeed) -OutputDirectory (Join-Path $PSScriptRoot '../target/rare-search-baseline')
$randomType = $game.GetType('Game.Random', $true)
$mathType = $engine.GetType('Engine.MathUtils', $true)
$hashMethod = $mathType.GetMethod('Hash', [Type[]]@([uint32]))
$wanted = [Collections.Generic.HashSet[int]]::new($WantedIds)
$found = [Collections.Generic.List[object]]::new()
$tested = 0
:search for ($cx = 0; $cx -lt $Extent; $cx++) {
    for ($cz = 0; $cz -lt $Extent; $cz++) {
        if ($wanted.Count -eq 0) { break search }
        $shore = $generator.CalculateOceanShoreDistance($cx * 16, $cz * 16)
        $temperature = $generator.CalculateTemperature($cx * 16 + 8, $cz * 16 + 8)
        $humidity = $generator.CalculateHumidity($cx * 16 + 8, $cz * 16 + 8)
        $candidate = $false
        $needGraves = $false
        foreach ($id in @(189,51,52,217,136,96,95,31,132)) { if ($wanted.Contains($id)) { $needGraves = $true; break } }
        if ($needGraves -and $shore -gt 10) {
            $state = $hashMethod.Invoke($null, @([uint32]($SearchSeed + $cx + 10323 * $cz)))
            $stateSigned = [BitConverter]::ToInt32([BitConverter]::GetBytes([uint32]$state))
            $rng = [Activator]::CreateInstance($randomType, @($stateSigned))
            if ($rng.Float() -lt 0.033 -and $rng.Int(0,1) -gt 0) { $candidate = $true }
        }
        if (($wanted.Contains(87) -or $wanted.Contains(86)) -and $shore -gt 50) {
            $rng = [Activator]::CreateInstance($randomType, @([int]($SearchSeed + $cx + 2113 * $cz)))
            if ($rng.Float() -lt 0.15 -and $rng.Int(0,2) -gt 0) { $candidate = $true }
        }
        if ($wanted.Contains(127) -and $humidity -lt 6 -and $temperature -gt 8) {
            $rng = [Activator]::CreateInstance($randomType, @([int]($SearchSeed + $cx + 1991 * $cz)))
            if ($rng.Float() -lt 0.5 -and $rng.Int(0,1) -gt 0) { $candidate = $true }
        }
        if (($wanted.Contains(131) -or $wanted.Contains(244)) -and $humidity -ge 10 -and $temperature -gt 6) {
            $rng = [Activator]::CreateInstance($randomType, @([int]($SearchSeed + $cx + 1495 * $cz)))
            if ($rng.Float() -lt 0.2 -and $rng.Int(0,1) -gt 0) { $candidate = $true }
        }
        if ($wanted.Contains(258) -and $generator.CalculateHeight($cx * 16 + 8, $cz * 16 + 8) -ge 188) { $candidate = $true }
        if ($wanted.Contains(14) -and $temperature -le 6 -and $humidity -ge 4 -and $humidity -le 10) { $candidate = $true }
        if (!$candidate) { continue }
        $terrain = [Activator]::CreateInstance($game.GetType('Game.Terrain', $true))
        Set-Property $subsystem 'Terrain' $terrain
        $chunk = $terrain.AllocateChunk($cx,$cz)
        $generator.GenerateChunkContentsPass1($chunk)
        $generator.GenerateChunkContentsPass2($chunk)
        foreach ($offset in @(@(-1,0),@(1,0),@(0,-1),@(0,1))) {
            $neighbor = $terrain.AllocateChunk($cx+$offset[0],$cz+$offset[1])
            $generator.GenerateChunkContentsPass1($neighbor)
            $generator.GenerateChunkContentsPass2($neighbor)
        }
        $generator.GenerateChunkContentsPass3($chunk)
        $generator.GenerateChunkContentsPass4($chunk)
        $tested++
        $cells = $chunk.GetType().GetField('Cells',$flags).GetValue($chunk)
        $counts = @{}
        foreach ($cell in $cells) { $id = $cell -band 1023; if ($wanted.Contains($id)) { $counts["$id"] = 1 + $counts["$id"] } }
        if ($counts.Count -gt 0) {
            foreach ($id in @($counts.Keys)) { $wanted.Remove([int]$id) | Out-Null }
            $found.Add([ordered]@{ seed = $SearchSeed; chunk = @($cx,$cz); counts = $counts })
            Write-Host "Found actual decorations at seed=$SearchSeed chunk=($cx,$cz): $($counts | ConvertTo-Json -Compress)"
        }
    }
}
[ordered]@{ found = $found; tested = $tested; missing = @($wanted) } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $PSScriptRoot '../target/rare-decoration-cases.json') -Encoding utf8
Write-Host "Tested $tested chunks; missing IDs: $($wanted -join ',')"
