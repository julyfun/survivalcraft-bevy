[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/blockdebris24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_block_debris_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$properties=Get-Content (Join-Path $root 'src/data/block-debris24.json') -Raw|ConvertFrom-Json
$cases=[Collections.Generic.List[object]]::new();$seen=[Collections.Generic.HashSet[string]]::new()
function Add-FactoryCase([int]$value,[single]$strength,[int]$temperature,[int]$humidity,[int]$seasonTemperature,[int]$seasonHumidity,$position){
 $key="$value,$strength,$temperature,$humidity,$seasonTemperature,$seasonHumidity,$($position-join',')"
 if($seen.Add($key)){$cases.Add([ordered]@{value=$value;strength=$strength;temperature=$temperature;humidity=$humidity;season_temperature=$seasonTemperature;season_humidity=$seasonHumidity;position=$position})}
}
foreach($profile in $properties.blocks){
 $samples=[Collections.Generic.HashSet[int]]::new();$null=$samples.Add(0)
 foreach($name in @('slots','colors','wild','sizes','materials')){
  $values=$profile.$name;$distinct=[Collections.Generic.HashSet[string]]::new()
  for($i=0;$i-lt$values.Count;$i++){if($distinct.Add([string]$values[$i])){$null=$samples.Add($i)}}
 }
 foreach($p in $profile.slot_exceptions){$null=$samples.Add([int]$p[0])}
 if($profile.deciduous){foreach($i in 0..31){$null=$samples.Add($i)}}
 foreach($data in ($samples|Sort-Object)){Add-FactoryCase ($profile.id-bor($data-shl14)) 1 12 12 0 0 @(0.5,65.5,0.5)}
 if($profile.factory-in@('LeavesBlock','CottonBlock','RyeBlock','TallGrassBlock','IvyBlock','ChristmasTreeBlock','GrassTrapBlock','KelpBlock','SeagrassBlock','FallenLeavesBlock')){
  foreach($climate in @(@(0,0,-6,3),@(15,15,6,-3))){foreach($data in @($samples|Sort-Object)){
   Add-FactoryCase ($profile.id-bor($data-shl14)) 0.35 $climate[0] $climate[1] $climate[2] $climate[3] @(-16.5,85.5,-16.5)
  }}
 }
}
$output=[Collections.Generic.List[object]]::new();$index=0
foreach($case in $cases){
 Setup-Debris @{position=$case.position;boxes=@();lights=@(15,15,15,15,15,15)}
 $cell=@([int][Math]::Floor($case.position[0]),[int][Math]::Floor($case.position[1]),[int][Math]::Floor($case.position[2]));$chunk=$exTerrain.GetChunkAtCell($cell[0],$cell[2]);$chunk.SetTemperatureFast(($cell[0]-band15),($cell[2]-band15),[int]$case.temperature);$chunk.SetHumidityFast(($cell[0]-band15),($cell[2]-band15),[int]$case.humidity);$exTerrain.SeasonTemperature=$case.season_temperature;$exTerrain.SeasonHumidity=$case.season_humidity
 # Source furniture factory falls back to its default texture when no design exists.
 Set-Property $exSub 'SubsystemFurnitureBlockBehavior' (New-ObjectOf 'Game.SubsystemFurnitureBlockBehavior')
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]42)
 $block=$blocks[$case.value-band1023];$pool=$block.CreateDebrisParticleSystem($exSub,$debrisPosition,[int]$case.value,[single]$case.strength)
 $output.Add([ordered]@{input=$case;factory=$block.GetType().GetMethod('CreateDebrisParticleSystem').DeclaringType.Name;initial=(Snapshot-Debris $pool);random=(Read-Field $pool 'm_random').State})
 $index++;if($index%100-eq0){Write-Host "Captured $index actual original fragment factories"}
}
$doc=[ordered]@{format='BLOCKDEBRIS-FACTORIES24/1';assemblies=$hashes;scope='Actual virtual CreateDebrisParticleSystem for every registered original block class plus distinct texture/color/wild/size/material branches, deciduous packed seasons and signed-position seasonal climates. Original constructor uses seed counter 42 and neighbor light 15. Furniture design registry intentionally empty, not a claim about populated custom designs. No method replacement.';cases=$output.ToArray()}
$file=Join-Path $OutputDirectory 'factories.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 26 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'factories-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count}) -Depth 10))
