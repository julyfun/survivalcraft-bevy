[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/chase-properties'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
$profiles=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$v.ContainsKey('CreatureSounds')){continue}
 $c=$null;if($v.ContainsKey('ChaseBehavior')){$c=$v['ChaseBehavior']}
 $q=$null;if($v.ContainsKey('FourLeggedModel')){$q=$v['FourLeggedModel']}
 $profiles[$v.DatabaseObject.Name]=[ordered]@{chase=($null-ne$c);day_range=$(if($c){[single]$c['DayChaseRange']}else{0});night_range=$(if($c){[single]$c['NightChaseRange']}else{0});day_time=$(if($c){[single]$c['DayChaseTime']}else{0});night_time=$(if($c){[single]$c['NightChaseTime']}else{0});mask=$(if($c){[int]$c['AutoChaseMask']}else{0});non_player=$(if($c){[single]$c['ChaseNonPlayerProbability']}else{0});attacked=$(if($c){[single]$c['ChaseWhenAttackedProbability']}else{0});touch=$(if($c){[single]$c['ChaseOnTouchProbability']}else{0});feed=($v.ContainsKey('RandomFeedBehavior')-or$v.ContainsKey('FeedBehavior'));auto_interact=$(if($v.ContainsKey('Miner')){[single]$v['Miner']['AutoInteractRate']}else{0});texture=$(if($q){[string]$q['TextureOverride']}else{''})}
}
$data=Join-Path $root 'src/data/chase24.json';$json=ConvertTo-Json -InputObject $profiles -Depth 12 -Compress;if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$json){[IO.File]::WriteAllText($data,$json)}
Write-Host "Extracted $($profiles.Count) inherited chase profiles"
