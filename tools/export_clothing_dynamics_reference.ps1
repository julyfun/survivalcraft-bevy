[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/clothing24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_clothing_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_clothing.ps1')
$raw=$game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null);$set=$clothingType.GetMethod('SetClothes')
function Put-Clothes($values){foreach($slot in 0..3){$vs=[int[]]@($values|Where-Object{[int]$raw[(($_-shr14)-band255)].Slot-eq$slot});$set.Invoke($clothing,@([Enum]::ToObject($slotType,$slot),$vs))|Out-Null}}
$armor=@()
foreach($mode in @('Survival','Creative')){foreach($index in 0..($raw.Length-1)){
 Setup-ClothingDynamics $mode 30;$value=203-bor($index-shl14);Put-Clothes @($value);$frames=@()
 foreach($power in @(-1,0,.01,1,10,100,1000)+@(1..48|ForEach-Object{[single]5})){$result=$clothing.ApplyArmorProtection([single]$power);$frames+=,[ordered]@{power=[single]$power;remaining=$result;state=(Clothing-DynamicsSnapshot)}}
 $armor+=,[ordered]@{mode=$mode;values=@($value);frames=$frames}
}}
foreach($mode in @('Survival','Creative')){
 Setup-ClothingDynamics $mode 30;$values=@();foreach($slot in 0..3){foreach($group in @($raw|Where-Object{[int]$_.Slot-eq$slot}|Group-Object Layer)){$c=@($group.Group|Sort-Object ArmorProtection -Descending)[0];$values+=,(203-bor([int]$c.Index-shl14))}};Put-Clothes $values;$frames=@()
 foreach($n in 0..299){$power=[single]$(if($n%7-eq0){1000}else{1+$n%20});$result=$clothing.ApplyArmorProtection($power);$frames+=,[ordered]@{power=$power;remaining=$result;state=(Clothing-DynamicsSnapshot)}}
 $armor+=,[ordered]@{mode=$mode;values=$values;frames=$frames}
}
Write-Host "Exported original armor $($armor.Count) scenes"
$wear=@();foreach($mode in @('Survival','Creative')){foreach($wet in @(0,1)){foreach($lowLevel in @($false,$true)){foreach($preworn in @($false,$true)){
 Setup-ClothingDynamics $mode 30;$values=@();foreach($slot in 0..3){foreach($group in @($raw|Where-Object{[int]$_.Slot-eq$slot}|Group-Object Layer)){$c=@($group.Group|Sort-Object ArmorProtection -Descending)[0];$values+=,(203-bor([int]$c.Index-shl14))}};Put-Clothes $values
 if($preworn){$values=@($values|ForEach-Object{$blocks[203].SetDamage($_,15)});Put-Clothes $values}
 Set-Property $clothingVitals 'Wetness' ([single]$wet);$frames=@();$dt=[single]0.5
 for($tick=0;$tick-le1200;$tick++){
  $time=[double]$tick*.5;Set-Property $clothingInfo 'TotalElapsedGameTime' $time;Set-Field $clothingClock 'm_gameTime' $time;Set-Field $clothingClock 'm_gameTimeDelta' $dt
  $phase=$tick%240;$motion=if($phase-lt100){'walk'}elseif($phase-lt160){'idle'}elseif($phase-lt200){'swim'}else{'jump'}
  Set-Property $clothingLocomotion 'LastWalkOrder' $(if($motion-eq'walk'){Vec2 1 0}else{$null});Set-Property $clothingLocomotion 'LastSwimOrder' $(if($motion-eq'swim'){Vec3 0 0 1}else{$null});Set-Property $clothingLocomotion 'LastJumpOrder' ([single]$(if($motion-eq'jump'){1}else{0}))
  if($lowLevel-and$tick-eq100){$clothingPlayer.PlayerData.Level=[single]0}
  $clothing.Update($dt)
  $frames+=,[ordered]@{time=$time;moving=($motion-ne'idle');level=$clothingPlayer.PlayerData.Level;state=(Clothing-DynamicsSnapshot)}
 }
 $wear+=,[ordered]@{mode=$mode;wet=[single]$wet;dt=$dt;values=$values;frames=$frames};Write-Host "Exported original wear $mode wet=$wet low=$lowLevel preworn=$preworn"
}}}}
$doc=[ordered]@{format='CLOTHINGDYNAMICS24/1';assemblies=$hashes;scope='Unmodified ApplyArmorProtection and Update, real drops, notifications and debris constructors. Rendering bypassed only through original public DrawClothedTexture=false, with matching fake target/skin dimensions. GUI messages execute against CPU widgets/fonts; no graphics/audio I/O.';armor=$armor;wear=$wear}
$file=Join-Path $OutputDirectory 'dynamics.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 26 -Compress));$rawBytes=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($rawBytes);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'dynamics-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();armor_cases=$armor.Count;armor_queries=($armor|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;wear_cases=$wear.Count;wear_frames=($wear|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
