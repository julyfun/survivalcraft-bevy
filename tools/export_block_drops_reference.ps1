[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/explosion24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
. (Join-Path $PSScriptRoot 'reference_block_drops.ps1')
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$records=Export-ReferenceDropMetadata
$result=[ordered]@{format='BD24/1';assemblies=$hashes;blocks=$records}
[IO.File]::WriteAllText((Join-Path $root 'src/data/block-drops24.json'),(ConvertTo-Json -InputObject $result -Depth 15 -Compress))
# A separate C# bridge checks every packed data value for pure masks, directly calling originals.
Add-Type -TypeDefinition @'
using System;
using System.Collections;
public static class DropMaskProbe {
 public static int Check(object b,int id,int zero,int high,int count,int flag,int[] xor) {
  var method=b.GetType().GetMethod("GetDropValues");
  var listType=method.GetParameters()[4].ParameterType;
  var list=(IList)Activator.CreateInstance(listType);
  var element=listType.GetGenericArguments()[0];
  var valueField=element.GetField("Value");var countField=element.GetField("Count");
  var args=new object[]{null,0,0,int.MaxValue,list,false};
  for(int data=0;data<262144;data++) {
   int expected=(flag!=0 && (data & flag)==0)?zero:high;
   if(!(flag!=0 && (data & flag)==0))for(int n=0;n<18;n++)if((data & (1<<n))==0 && (flag & (1<<n))==0)expected^=xor[n];
   list.Clear();args[1]=id|(data<<14);method.Invoke(b,args);
   if(list.Count!=1 || (int)valueField.GetValue(list[0])!=expected || (int)countField.GetValue(list[0])!=count) return data;
  }
  return -1;
 }
}
'@
$verified=0
foreach($r in $records){if(!$r.Contains('high')){continue};$bad=[DropMaskProbe]::Check($blocks[$r.id],[int]$r.id,[int]$r.zero,[int]$r.high,[int]$r.count,[int]$r.flag,[int[]]$r.clear_xor);if($bad-ge0){throw "Drop mask $($r.id) $($r.method) failed at $bad"};$verified++}
Write-Host "Verified $verified pure drop transforms over all 262144 data values"
$rows=@();$randomType=$game.GetType('Game.Random')
foreach($i in 0..1023){
 $b=$blocks[$i];$baseRng=[Activator]::CreateInstance($randomType,@([int](9217-bxor$b.BlockIndex)));Set-Field $b 'Random' $baseRng
 $leafRng=$null;$leafField=$null;$leafType=$b.GetType();while($leafType){$leafField=$leafType.GetField('m_random',$flags);if($leafField){break};$leafType=$leafType.BaseType};if($leafField){$leafRng=[Activator]::CreateInstance($randomType,@([int](31337-bxor$b.BlockIndex)));Set-Field $b 'm_random' $leafRng}
 $frames=@();$method=$b.GetType().GetMethod('GetDropValues').DeclaringType.Name
 $values=@(0,1,2,3,7,8,15,16,31,32,63,127,255,511,1023,4095,65536)
 if($method-eq'CairnBlock'){$values=@(0,1,2,3)}
 foreach($d in $values){foreach($tool in @(0,1,4)){foreach($next in @(0,$i)){
  $before=$baseRng.State;$beforeLeaf=if($leafRng){$leafRng.State}else{0}
  $expected=Reference-Drops $b ($i-bor($d-shl14)) $next $tool
  $frames+=,[ordered]@{value=($i-bor($d-shl14));next=$next;tool=$tool;expected=$expected;random_before=$before;random_after=$baseRng.State;leaf_before=$beforeLeaf;leaf_after=$(if($leafRng){$leafRng.State}else{0})}
 }}}
 $rows+=,[ordered]@{id=$i;frames=$frames}
}
$data=[ordered]@{format='BD24/1';assemblies=$hashes;mask_types=$verified;cases=$rows}
$json=ConvertTo-Json -InputObject $data -Depth 25 -Compress;$bytes=[Text.Encoding]::UTF8.GetBytes($json)
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'drops.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$zip.Write($bytes,0,$bytes.Length)}finally{$zip.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='BD24/1';assemblies=$hashes;metadata_sha256=(Get-FileHash (Join-Path $root 'src/data/block-drops24.json')).Hash.ToLowerInvariant();mask_types=$verified;mask_data_probes=($verified*262144);operations=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;sha256=([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'drops-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
