[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/ladders24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$name='SharpDX.XAudio2.dll';$path=Join-Path $PackageDirectory $name;$dest=Join-Path $runtime $name
if(!(Test-Path -LiteralPath $dest)){[IO.File]::WriteAllBytes($dest,[IO.File]::ReadAllBytes($path))}
if((Get-FileHash $path).Hash-ne(Get-FileHash $dest).Hash){throw 'Wrong XAudio2 dependency'}
[Reflection.Assembly]::LoadFrom($dest)|Out-Null
$sound=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Audio.Sound'))
$cases=@();foreach($i in -128..128){$value=[single]($i/32.);$sound.Volume=$value;$sound.Pitch=$value;$cases+=,[ordered]@{input=$value;volume=$sound.Volume;pitch=$sound.Pitch}}
$doc=[ordered]@{format='AUDIO-DEVICE24/1';assemblies=$hashes;scope='Actual unmodified Engine.Audio.BaseSound.Volume/Pitch setters/getters on a Sound with null source voice. No device allocation, method patching or original speaker playback claim.';cases=$cases}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'device.json'),(ConvertTo-Json -InputObject $doc -Depth 12 -Compress))
