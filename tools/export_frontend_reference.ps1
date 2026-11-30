[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/frontend-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$method=$game.GetType('Game.DataSizeFormatter').GetMethod('Format')
$rows=@()
foreach($digits in @(2,3)) {
    foreach($bytes in @([long]0,1,512,1023,1024,1536,2048,10239,10240,1048575,1048576,1048577,1294991,1294992,1294993,5242880,10485760,104857599,104857600,1048576000,1073741823,1073741824,1073741825,1099511627776)) {
        $rows+=,[ordered]@{bytes=$bytes;digits=$digits;text=$method.Invoke($null,@([long]$bytes,[int]$digits))}
    }
}
$doc=[ordered]@{scope='Unmodified original DataSizeFormatter.Format, including f32 units and custom-format rounding; no GUI click is claimed.';cases=$rows}
$file=Join-Path $OutputDirectory 'reference.json'
[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 6 -Compress))
[ordered]@{cases=$rows.Count;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()}|ConvertTo-Json
