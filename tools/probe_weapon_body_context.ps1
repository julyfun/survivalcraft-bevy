[CmdletBinding()]
param([string]$PackageDirectory)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory (Join-Path $PSScriptRoot '../target/weapon-aim-body-context') -SetupOnly
$rows=@()
foreach($enabled in @($false,$true)){
 foreach($factor in @(0,.0001,.8,1)){
  $probe=New-ObjectOf 'Game.ComponentBody';Set-Property $probe 'BoxSize' (Vec3 .6 1.77 .6);$probe.Position=Vec3 .5 65 2.5
  Set-Property $probe 'CanCrouch' $enabled;Set-Property $probe 'CrouchFactor' ([single]$factor)
  $b=$probe.BoundingBox
  $rows+=,[ordered]@{can_crouch=$probe.CanCrouch;requested=[single]$factor;actual=$probe.CrouchFactor;bounds_min=@($b.Min.X,$b.Min.Y,$b.Min.Z);bounds_max=@($b.Max.X,$b.Max.Y,$b.Max.Z)}
 }
}
$doc=[ordered]@{assemblies=$hashes;scope='Actual original ComponentBody.CrouchFactor setter and BoundingBox getter. Controlled CanCrouch/BoxSize/position. No body simulation or gameplay input claim.';rows=$rows}
[IO.File]::WriteAllText((Join-Path $root 'validation/weapon-aim-body-context.json'),(ConvertTo-Json -InputObject $doc -Depth 12))
