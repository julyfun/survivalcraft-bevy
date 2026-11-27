# Execute the installed 2.4.40.8 generator, not a translation of its algorithms.
# PowerShell 7: pwsh -File tools/export_terrain_reference.ps1
[CmdletBinding()]
param(
    [string]$PackageDirectory,
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '../tests/fixtures/terrain24'),
    [int[]]$Seeds = @(9217, 0, 42, -1, 2147483647, -2147483648),
    [ValidateRange(2, 4)][int]$Passes = 4,
    [switch]$Reverse
)
$ErrorActionPreference = 'Stop'
if (!$PackageDirectory) {
    $PackageDirectory = (Get-AppxPackage -Name 20961CandyRufusGames.Survivalcraft2).InstallLocation
}
if (!$PackageDirectory) { throw 'Supply -PackageDirectory with the original 2.4.40.8 assemblies.' }
$root = Split-Path $PSScriptRoot
$runtime = Join-Path $root 'target/reference-runtime'
New-Item -ItemType Directory -Path $runtime, $OutputDirectory -Force | Out-Null
$hashes = [ordered]@{}
foreach ($name in @('Engine.dll', 'EntitySystem.dll', 'Survivalcraft.exe')) {
    $bytes = [IO.File]::ReadAllBytes((Join-Path $PackageDirectory $name))
    $hashes[$name] = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
    # WindowsApps permits reading but can deny LoadFrom. Load an unmodified local copy.
    [IO.File]::WriteAllBytes((Join-Path $runtime $name), $bytes)
}
if ($hashes['Survivalcraft.exe'] -ne '74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71') {
    throw 'Reference executable hash differs from the pinned Survivalcraft 2.4.40.8.'
}
$engine = [Reflection.Assembly]::LoadFrom((Join-Path $runtime 'Engine.dll'))
$entities = [Reflection.Assembly]::LoadFrom((Join-Path $runtime 'EntitySystem.dll'))
$game = [Reflection.Assembly]::LoadFrom((Join-Path $runtime 'Survivalcraft.exe'))
$flags = [Reflection.BindingFlags]'Instance,NonPublic,Public'
$staticFlags = [Reflection.BindingFlags]'Static,NonPublic,Public'
# UWP TypeCache scans Package.Current, unavailable in a headless PowerShell host.
# Register the original Engine converters directly; their parsing is unchanged.
$converterType = $engine.GetType('Engine.Serialization.HumanReadableConverter', $true)
$converters = $converterType.GetField('m_humanReadableConvertersByType', $staticFlags).GetValue($null)
$engine.GetType('Engine.Serialization.TypeCache', $true).GetField('m_rescanAssemblies', $staticFlags).SetValue($null, $false)
foreach ($name in @('String', 'Boolean', 'Int32', 'Single', 'Vector3', 'Enum')) {
    $type = $engine.GetType("Engine.Serialization.${name}HumanReadableConverter", $true)
    foreach ($attribute in $type.GetCustomAttributes($false)) {
        if ($attribute.GetType().FullName -eq 'Engine.Serialization.HumanReadableConverterAttribute') {
            $converter = [Activator]::CreateInstance($type)
            foreach ($key in $attribute.Types) { $converters[$key] = $converter }
        }
    }
}
function New-Uninitialized([Type]$type) {
    [Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($type)
}
function Set-Field($obj, [string]$name, $value) {
    $obj.GetType().GetField($name, $flags).SetValue($obj, $value)
}
function Set-Property($obj, [string]$name, $value) {
    $obj.GetType().GetProperty($name, $flags).SetValue($obj, $value)
}
# Pass 3 needs block metadata and fluid type identities, but no GPU meshes/textures.
# Populate the same concrete types and use the original LoadBlocksData method.
if ($Passes -ge 3) {
    $manager = $game.GetType('Game.BlocksManager', $true)
    $blockType = $game.GetType('Game.Block', $true)
    $fluidType = $game.GetType('Game.FluidBlock', $true)
    $blocks = [Array]::CreateInstance($blockType, 1024)
    $fluids = [Array]::CreateInstance($fluidType, 1024)
    $data = [IO.File]::ReadAllText((Join-Path $root 'assets/imported/BlocksData.txt'))
    foreach ($line in $data.Split("`n") | Select-Object -Skip 1) {
        $name = $line.Split(';')[0].Trim()
        if (!$name) { continue }
        $type = $game.GetType("Game.$name", $true)
        $id = $type.GetField('Index', $staticFlags).GetValue($null)
        $block = [Activator]::CreateInstance($type)
        $block.BlockIndex = $id
        $blocks[$id] = $block
        if ($fluidType.IsInstanceOfType($block)) { $fluids[$id] = $block }
    }
    for ($i = 0; $i -lt $blocks.Length; $i++) {
        if (!$blocks[$i]) { $blocks[$i] = $blocks[0] }
    }
    $manager.GetField('m_blocks', $staticFlags).SetValue($null, $blocks)
    $manager.GetField('m_fluidBlocks', $staticFlags).SetValue($null, $fluids)
    $manager.GetMethod('LoadBlocksData', $staticFlags).Invoke($null, @($data)) | Out-Null
    $hashes['BlocksData.txt'] = (Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt') -Algorithm SHA256).Hash.ToLowerInvariant()
}
$cases = [Collections.Generic.List[object]]::new()
$generatorType = $game.GetType('Game.TerrainContentsGenerator24', $true)
[Runtime.CompilerServices.RuntimeHelpers]::RunClassConstructor($generatorType.TypeHandle)
# CreateBrushes always uses Game.Random(24), independently of the world seed.
# Export immutable kernels once; Rust owns placement, random streams and painting.
$brushNames = @('coal','copper','iron','saltpeter','sulphur','diamond','germanium',
    'dirtPocket','gravelPocket','limestonePocket','clayPocket','sandPocket','basaltPocket',
    'granitePocket','waterPocket','magmaPocket')
$groups = [Collections.Generic.List[object]]::new()
foreach ($name in $brushNames) { $groups.Add($generatorType.GetField("m_${name}Brushes", $staticFlags).GetValue($null)) }
$caves = $generatorType.GetField('m_caveBrushesByType', $staticFlags).GetValue($null)
foreach ($group in $caves) { $groups.Add($group) }
function Export-BrushTable($brushGroups, [string]$fileName) {
$brushStream = [IO.MemoryStream]::new()
$brushWriter = [IO.BinaryWriter]::new($brushStream)
$brushWriter.Write([Text.Encoding]::ASCII.GetBytes('T24B'))
$brushWriter.Write([int]$brushGroups.Count)
foreach ($group in $brushGroups) {
    $brushWriter.Write([int]$group.Count)
    foreach ($brush in $group) {
        $brushWriter.Write([int]$brush.Cells.Length)
        foreach ($cell in $brush.Cells) {
            $brushWriter.Write([sbyte]$cell.X); $brushWriter.Write([sbyte]$cell.Y); $brushWriter.Write([sbyte]$cell.Z)
            $brushWriter.Write([int]$cell.Value)
        }
    }
}
$brushWriter.Flush()
$brushBytes = $brushStream.ToArray()
$brushDirectory = Join-Path $root 'src/data'
New-Item -ItemType Directory -Path $brushDirectory -Force | Out-Null
$brushOutput = [IO.File]::Create((Join-Path $brushDirectory "$fileName.gz"))
$brushZip = [IO.Compression.GZipStream]::new($brushOutput, [IO.Compression.CompressionLevel]::SmallestSize)
$brushZip.Write($brushBytes); $brushZip.Dispose(); $brushOutput.Dispose(); $brushWriter.Dispose(); $brushStream.Dispose()
$hashes[$fileName] = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($brushBytes)).ToLowerInvariant()
}
Export-BrushTable $groups 'terrain-brushes24.bin'
# PlantsManager builds immutable kernels using Game.Random(33).
$plantsType = $game.GetType('Game.PlantsManager', $true)
[Runtime.CompilerServices.RuntimeHelpers]::RunClassConstructor($plantsType.TypeHandle)
$treeGroups = $plantsType.GetField('m_treeBrushesByType', $staticFlags).GetValue($null)
Export-BrushTable $treeGroups 'tree-brushes24.bin'
if ($Passes -ge 3) {
    # Original metadata used during generation; independent of render assets.
    $metadata = [byte[]]::new(1024)
    $leavesType = $game.GetType('Game.LeavesBlock', $true)
    $waterType = $game.GetType('Game.WaterBlock', $true)
    for ($i = 0; $i -lt 1024; $i++) {
        $block = $blocks[$i]
        $flagsByte = [int]$block.IsCollidable + 2 * [int]$block.IsTransparent
        if (!$block.IsTransparent -or $leavesType.IsInstanceOfType($block)) { $flagsByte += 4 }
        if ($fluidType.IsInstanceOfType($block)) { $flagsByte += 8 }
        if ($waterType.IsInstanceOfType($block)) { $flagsByte += 16 }
        $metadata[$i] = [byte]$flagsByte
    }
    [IO.File]::WriteAllBytes((Join-Path $root 'src/data/generation-blocks24.bin'), $metadata)
    $hashes['generation-blocks24.bin'] = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($metadata)).ToLowerInvariant()
}
$coordinates = @(@(-1,-1), @(0,-1), @(-1,0), @(0,0), @(-9,0), @(32,32),
    @(-8,0), @(-9,1), @(-8,1), @(-1,-9), @(0,-9), @(-9,-9),
    @(0,32), @(0,72), @(0,105), @(2,111), @(3,34), @(3,77), @(3,84), @(11,65),
    @(8,125), @(11,123), @(29,58), @(33,64), @(49,144), @(128,241))
if ($Reverse) { [Array]::Reverse($coordinates) }
foreach ($seed in $Seeds) {
    # Supply only the project services used by the real generator constructor.
    # No generator fields or algorithms are replaced.
    $project = New-Uninitialized $entities.GetType('GameEntitySystem.Project', $true)
    $listField = $project.GetType().GetField('m_subsystems', $flags)
    $list = [Activator]::CreateInstance($listField.FieldType)
    $terrain = [Activator]::CreateInstance($game.GetType('Game.Terrain', $true))
    $subsystem = New-Uninitialized $game.GetType('Game.SubsystemTerrain', $true)
    $info = New-Uninitialized $game.GetType('Game.SubsystemGameInfo', $true)
    $settings = [Activator]::CreateInstance($game.GetType('Game.WorldSettings', $true))
    Set-Property $info 'WorldSettings' $settings
    Set-Property $info 'WorldSeed' $seed
    Set-Property $subsystem 'Terrain' $terrain
    Set-Property $subsystem 'SubsystemGameInfo' $info
    $entities.GetType('GameEntitySystem.Subsystem', $true).GetField('m_project', $flags).SetValue($subsystem, $project)
    $list.Add($info)
    $list.Add((New-Uninitialized $game.GetType('Game.SubsystemBottomSuckerBlockBehavior', $true)))
    $listField.SetValue($project, $list)
    $generator = [Activator]::CreateInstance($game.GetType('Game.TerrainContentsGenerator24', $true), @($subsystem))
    foreach ($coord in $coordinates) {
        $cx, $cz = $coord
        # Reset each case and provide an unmodified pass-2 halo for cave water checks.
        # Thus fixture results are independent of the order cases are exported.
        $terrain = [Activator]::CreateInstance($game.GetType('Game.Terrain', $true))
        Set-Property $subsystem 'Terrain' $terrain
        $chunk = $terrain.AllocateChunk($cx, $cz)
        for ($pass = 1; $pass -le $Passes; $pass++) {
            if ($pass -eq 3) {
                foreach ($offset in @(@(-1,0), @(1,0), @(0,-1), @(0,1))) {
                    $neighbor = $terrain.AllocateChunk($cx + $offset[0], $cz + $offset[1])
                    $generator.GenerateChunkContentsPass1($neighbor)
                    $generator.GenerateChunkContentsPass2($neighbor)
                }
            }
            $generator.GetType().GetMethod("GenerateChunkContentsPass$pass").Invoke($generator, @($chunk)) | Out-Null
            $cells = $chunk.GetType().GetField('Cells', $flags).GetValue($chunk)
            $shafts = $chunk.GetType().GetField('Shafts', $flags).GetValue($chunk)
            # T24P: little endian seed i32, chunk x/z i32, pass u32,
            # then 65,536 packed u32 cells, then 256 (temperature,humidity) u8 pairs.
            # Cells: y + 256*(x + 16*z). Shafts: x + 16*z. Lighting stays separate.
            $stream = [IO.MemoryStream]::new()
            $writer = [IO.BinaryWriter]::new($stream)
            $writer.Write([Text.Encoding]::ASCII.GetBytes('T24P'))
            $writer.Write([int]$seed); $writer.Write([int]$cx); $writer.Write([int]$cz); $writer.Write([int]$pass)
            $buffer = [byte[]]::new(65536 * 4)
            [Buffer]::BlockCopy($cells, 0, $buffer, 0, $buffer.Length)
            $writer.Write($buffer)
            foreach ($shaft in $shafts) {
                $writer.Write([byte](($shaft -shr 8) -band 15))
                $writer.Write([byte](($shaft -shr 12) -band 15))
            }
            $writer.Flush()
            $raw = $stream.ToArray()
            $file = "seed-$seed-chunk-$cx-$cz-pass-$pass.bin.gz"
            $output = [IO.File]::Create((Join-Path $OutputDirectory $file))
            $zip = [IO.Compression.GZipStream]::new($output, [IO.Compression.CompressionLevel]::SmallestSize)
            $zip.Write($raw); $zip.Dispose(); $output.Dispose(); $writer.Dispose(); $stream.Dispose()
            $cases.Add([ordered]@{ seed = $seed; chunk = @($cx,$cz); pass = $pass; file = $file; sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($raw)).ToLowerInvariant() })
        }
    }
    Write-Host "Exported original passes 1..$Passes for seed $seed"
}
$manifest = [ordered]@{
    format = 'T24P/1'; version = '2.4.40.8'; source = 'Original assembly methods, empty target chunk; cardinal neighbors at pass 2 for pass 3; no lighting, growth, or player edits'
    command = 'pwsh -File tools/export_terrain_reference.ps1'
    settings = @{ TerrainGenerationMode = 'Continent'; BiomeSize = 1; TemperatureOffset = 0; HumidityOffset = 0; SeaLevelOffset = 0 }
    assemblies = $hashes; cases = $cases
}
$manifest | ConvertTo-Json -Depth 10 | Set-Content (Join-Path $OutputDirectory 'manifest.json') -Encoding utf8
