[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/combat24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
Add-Type -TypeDefinition @'
using System;
public static class OriginalMeleeProperties {
 public static float[] Period(Func<int,float> getter,int id) {
  var values=new float[262144];for(int i=0;i<values.Length;i++)values[i]=getter(id|(i<<14));
  for(int n=1;n<=values.Length;n*=2){bool same=true;for(int i=n;i<values.Length;i++)if(BitConverter.SingleToInt32Bits(values[i])!=BitConverter.SingleToInt32Bits(values[i%n])){same=false;break;}if(same){var result=new float[n];Array.Copy(values,result,n);return result;}}
  throw new Exception("No period");
 }
}
'@
$properties=@()
foreach($id in 0..1023){$b=$blocks[$id];if($b.BlockIndex-ne$id){continue}
 $power=$b.GetType().GetMethod('GetMeleePower').CreateDelegate([Func[int,single]],$b)
 $probability=$b.GetType().GetMethod('GetMeleeHitProbability').CreateDelegate([Func[int,single]],$b)
 $properties+=,[ordered]@{id=$id;power=@([OriginalMeleeProperties]::Period($power,$id));probability=@([OriginalMeleeProperties]::Period($probability,$id))}
}
$profiles=[ordered]@{}
foreach($vd in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$vd.ContainsKey('Miner')-or!$vd.ContainsKey('Locomotion')){continue}
 $creatureKey=if($vd.ContainsKey('Creature')){'Creature'}elseif($vd.ContainsKey('Player')){'Player'}else{continue}
 $name=$vd.DatabaseObject.Name;Setup-Navigation $name
 $stats=New-ObjectOf 'Game.SubsystemPlayerStats';$project=Read-Field $exSub 'm_project';(Read-Field $project 'm_subsystems').Add($stats);Set-Field $stats 'm_project' $project
 $spawn=New-ObjectOf 'Game.ComponentSpawn';Set-Field $spawn 'm_entity' $entity;(Read-Field $entity 'm_components').Add($spawn)
 Nav-Load $footCreature $vd[$creatureKey]
 $profiles[$name]=[ordered]@{power=[single]$vd['Miner']['AttackPower'];category=[int]$footCreature.Category;name=$footCreature.DisplayName;verbs=@($footCreature.KillVerbs);resilience=[single]$vd['Health']['AttackResilience']}
}
$body=@($listContent.Invoke($null,@('Audio/Impacts/Body'))|ForEach-Object{$_.Name})
$doc=[ordered]@{format='COMBAT-PROPERTIES24/1';assemblies=$hashes;scope='Actual unmodified melee power/probability getters for every registered block and all packed data variants, actual inherited Miner/Health metadata and Creature.Load display name/kill verbs; no simulation claim.';blocks=$properties;profiles=$profiles;body_sounds=$body;swoosh='Audio/Swoosh'}
$data=Join-Path $root 'src/data/combat24.json';$text=ConvertTo-Json -InputObject $doc -Depth 16 -Compress
if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$text){[IO.File]::WriteAllText($data,$text)}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'properties-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $data).Hash.ToLowerInvariant();registered_blocks=$properties.Count;getter_calls=($properties.Count*262144*2);profiles=$profiles.Count}) -Depth 8))
Write-Host "Captured actual melee properties $($properties.Count) blocks / $($profiles.Count) profiles"
