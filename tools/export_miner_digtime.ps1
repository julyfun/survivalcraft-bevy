[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/miner24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_miner_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
# This helper only orchestrates calls through a delegate to the actual private
# method. It does not contain or replace any game calculation.
Add-Type -TypeDefinition 'public static class MinerActualCalls { public static float[] Grid(System.Func<int,int,float> f,int[] ids){var values=new float[ids.Length*ids.Length];int n=0;foreach(int a in ids)foreach(int b in ids)values[n++]=f(a,b);return values;} }'
$ids=[int[]]@(0..1023|Where-Object{$blocks[$_].BlockIndex-eq$_});$grids=@();$levels=@()
foreach($mode in @('Creative','Challenging','Adventure')){
 Setup-Miner @{mode=$mode;tool=0}
 $method=$miner.GetType().GetMethod('CalculateDigTime',$flags);$call=$method.CreateDelegate([Func[int,int,single]],$miner)
 foreach($strength in @([single]0,[single]0.45,[single]1,[single]1.8)){
  Set-Property $minerLevel 'StrengthFactor' $strength
  $values=[MinerActualCalls]::Grid($call,$ids)
  $times=[object[]]::new($values.Length);for($i=0;$i-lt$values.Length;$i++){if(![single]::IsPositiveInfinity($values[$i])){$times[$i]=$values[$i]}}
  $grids+=,[ordered]@{mode=$mode;strength=$strength;times=$times}
 }
 foreach($enabled in @($false,$true)){
  $minerSettings.AreAdventureSurvivalMechanicsEnabled=$enabled
  foreach($level in @([single]0,[single]1,[single]3,[single]10,[single]100)){
   $minerPlayer.PlayerData.Level=$level;$sufficient=@();foreach($id in $ids){$sufficient+=,$miner.GetType().GetMethod('IsLevelSufficientForTool',$flags).Invoke($miner,@([int]$id))}
   $levels+=,[ordered]@{mode=$mode;mechanics=$enabled;level=$level;sufficient=$sufficient}
  }
 }
 Write-Host "Exported actual CalculateDigTime all pairs: $mode"
}
$doc=[ordered]@{format='MINER-DIGTIME24/1';assemblies=$hashes;scope='Closed delegates to actual unmodified ComponentMiner.CalculateDigTime, and actual IsLevelSufficientForTool. All registered target/tool pairs. Null time denotes positive infinity. Strength supplied as controlled ComponentLevel output; its full calculation is a separate subsystem.';ids=$ids;grids=$grids;levels=$levels}
$file=Join-Path $OutputDirectory 'digtime.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
