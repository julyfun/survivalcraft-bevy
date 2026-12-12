<#
.SYNOPSIS
Remove known disposable test artifacts, preview copies, and spare build caches.
.PARAMETER Before
Optionally restrict cleanup to directories whose contents all predate this time.
.EXAMPLE
.\tools\clean-target.ps1 -WhatIf
.EXAMPLE
.\tools\clean-target.ps1 -Before '2026-12-07T01:00:00'
#>
[CmdletBinding(SupportsShouldProcess)]
param([datetime]$Before = [datetime]::MaxValue)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$targetPath = Join-Path $repo 'target'
if (!(Test-Path -LiteralPath $targetPath)) {
    Write-Output 'No target directory to clean.'
    return
}
$target = Get-Item -LiteralPath $targetPath -Force
$reparsePoint = [IO.FileAttributes]::ReparsePoint
if (!$target.PSIsContainer -or ($target.Attributes -band $reparsePoint)) {
    throw "Expected an ordinary target directory directly under $repo"
}

$temporaryPatterns = @(
    '*-qa', '*-qa-*', '*-smoke', '*-smoke-*', 'web-edge-??????',
    'web-*-candidate', 'web-*-symbols', 'web-*-bench', 'web-lag-native', 'web-120fps-native',
    'region-browser-test-*', '*-release-source-*', 'multiplayer-958ae8adb949', '__pycache__'
)
$spareBuildCaches = @('debug', 'flycheck0', 'wasm32-unknown-unknown', 'headless-management-tests')
$keptFolders = @('dev', 'wasm', 'wasm-tools', 'web-preview', 'web-python', 'reference-runtime', 'macos-transfer')
$processes = Get-CimInstance Win32_Process
$runningCommands = @($processes | Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine } |
    ForEach-Object { $_.CommandLine.Replace('/', '\') })
$building = @($processes | Where-Object { $_.Name -in @('cargo.exe', 'rustc.exe') }).Count -gt 0

function Test-TemporaryDirectory([IO.DirectoryInfo]$folder) {
    if ($folder.Name -in $keptFolders) { return $false }
    if ($folder.Name -in $spareBuildCaches) { return !$building }
    # Preview copies carry either a generated bundle or the gateway's build pointer.
    if ($folder.Name -like 'web-*' -and (
        [IO.File]::Exists((Join-Path $folder.FullName 'game_bg.wasm')) -or
        ([IO.File]::Exists((Join-Path $folder.FullName 'current')) -and
            [IO.Directory]::Exists((Join-Path $folder.FullName 'builds')))
    )) { return $true }
    if ($folder.Name -match '(?:^|-)(?:backup|before|previous)(?:-|$)') { return $false }
    foreach ($pattern in $temporaryPatterns) {
        if ($folder.Name -like $pattern) { return $true }
    }
    return $false
}

function Get-RemovableBytes([IO.DirectoryInfo]$folder) {
    $pending = [Collections.Generic.Stack[IO.FileSystemInfo]]::new()
    $pending.Push($folder)
    $bytes = 0L
    while ($pending.Count) {
        $item = $pending.Pop()
        if (($item.Attributes -band $reparsePoint) -or $item.LastWriteTime -ge $Before -or
            $item.Name -in @('.git', 'Worlds', 'Project.xml') -or
            $item.Name -match '\.(server\.json|regions|scworld|bundle)$') {
            return
        }
        if ($item -is [IO.DirectoryInfo]) {
            foreach ($child in $item.EnumerateFileSystemInfos()) {
                $pending.Push($child)
            }
        } else {
            $bytes += $item.Length
        }
    }
    return $bytes
}

$count = 0
$total = 0L
$failed = 0
foreach ($folder in Get-ChildItem -LiteralPath $target.FullName -Directory -Force) {
    try {
        if ($folder.LastWriteTime -ge $Before -or ($folder.Attributes -band $reparsePoint) -or
            !(Test-TemporaryDirectory $folder)) { continue }
        $inUse = $runningCommands | Where-Object {
            $_.IndexOf($folder.FullName, [StringComparison]::OrdinalIgnoreCase) -ge 0
        } | Select-Object -First 1
        if ($inUse) {
            Write-Output "In use: $($folder.Name)"
            continue
        }

        $folder = Get-Item -LiteralPath $folder.FullName -Force
        if (!$folder.PSIsContainer -or $folder.Parent.FullName -ne $target.FullName) {
            throw 'Directory is no longer a direct child of target.'
        }
        $bytes = Get-RemovableBytes $folder
        if ($null -eq $bytes) { continue }
        $size = '{0:N1} MiB' -f ($bytes / 1MB)
        if ($PSCmdlet.ShouldProcess($folder.FullName, "Remove disposable directory ($size)")) {
            Remove-Item -LiteralPath $folder.FullName -Recurse -Force -Confirm:$false
            Write-Output "Removed $($folder.Name) ($size)"
        } elseif (!$WhatIfPreference) {
            continue
        }
        $count++
        $total += $bytes
    } catch {
        $failed++
        Write-Warning "Could not clean $($folder.Name). $($_.Exception.Message)"
    }
}

$verb = if ($WhatIfPreference) { 'Eligible' } else { 'Removed' }
Write-Output ('{0} directories: {1} ({2:N1} MiB), errors {3}.' -f $verb, $count, ($total / 1MB), $failed)
if ($failed) { throw 'Some directories could not be cleaned.' }
