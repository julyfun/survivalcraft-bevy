[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/level24'),[switch]$SetupOnly)
$levelSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_clothing_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Setup-Level {
 Setup-Clothing
 $script:levelPlayer=New-Blank 'Game.ComponentPlayer';$script:levelData=New-Blank 'Game.PlayerData'
 $script:levelVital=New-ObjectOf 'Game.ComponentVitalStats';$script:levelSick=New-ObjectOf 'Game.ComponentSickness';$script:levelFlu=New-ObjectOf 'Game.ComponentFlu'
 $script:levelSettings=New-ObjectOf 'Game.WorldSettings';$info=New-Blank 'Game.SubsystemGameInfo';Set-Property $info 'WorldSettings' $levelSettings
 Set-Property $levelPlayer 'PlayerData' $levelData;Set-Property $levelPlayer 'ComponentClothing' $clothing;Set-Property $levelPlayer 'ComponentVitalStats' $levelVital
 Set-Property $levelPlayer 'ComponentSickness' $levelSick;Set-Property $levelPlayer 'ComponentFlu' $levelFlu
 $script:level=New-Blank 'Game.ComponentLevel';Set-Field $level 'm_componentPlayer' $levelPlayer;Set-Field $level 'm_subsystemGameInfo' $info
 $script:levelPuke=New-Blank 'Game.PukeParticleSystem'
}
function Set-LevelContext([bool]$female,[single]$value,[single]$stamina,[int]$mode,[int]$diseases){
 Set-Field $levelData 'm_playerClass' ([Enum]::ToObject($game.GetType('Game.PlayerClass'),[int]$female));$levelData.Level=$value
 Set-Property $levelVital 'Stamina' $stamina;$levelSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode)
 Set-Field $levelSick 'm_sicknessDuration' ([single][int](($diseases-band1)-ne0));Set-Field $levelSick 'm_pukeParticleSystem' $(if($diseases-band2){$levelPuke}else{$null})
 Set-Field $levelFlu 'm_fluDuration' ([single][int](($diseases-band4)-ne0));Set-Field $levelFlu 'm_coughDuration' ([single][int](($diseases-band8)-ne0))
}
function Level-Factors {
 $resilience=$level.CalculateResilienceFactor($null)
 return ,@($level.CalculateStrengthFactor($null),$(if([single]::IsPositiveInfinity($resilience)){$null}else{$resilience}),$level.CalculateSpeedFactor($null),$level.CalculateHungerFactor($null))
}
if($levelSetupOnly){return}
Setup-Level
$rows=[Collections.Generic.List[object]]::new()
$levels=@(-1,1,1.9999999,2,2.9999998,5,10.75,20.999998,21,21.000002,100)
$staminas=@(0,.00001,.1,.24999999,.25,.25000003,.5,.99999994,1)
foreach($female in @($false,$true)){foreach($mode in 0..5){foreach($lv in $levels){foreach($st in $staminas){foreach($d in 0..15){
 Set-LevelContext $female $lv $st $mode $d
 $rows.Add(@([int]$female,[single]$lv,[single]$st,$mode,$d,(Level-Factors)))
}}};Write-Host "Executed original factors female=$female mode=$mode"}}
$garments=[Collections.Generic.List[object]]::new();$metadata=$game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null)
$sets=[Collections.Generic.List[object]]::new();$sets.Add(@())
foreach($g in $metadata){$sets.Add(@(203-bor($g.Index-shl14)))}
$sets.Add(@(@(18,6,7,26,8)|ForEach-Object{203-bor($_-shl14)}))
$sets.Add(@(@(32,37,1,0,26,29)|ForEach-Object{203-bor($_-shl14)}))
foreach($values in $sets){
 foreach($slot in 0..3){$vs=[int[]]@($values|Where-Object{[int]$metadata[(($_-shr14)-band255)].Slot-eq$slot});$clothingType.GetMethod('SetClothes').Invoke($clothing,@([Enum]::ToObject($slotType,$slot),$vs))|Out-Null}
 foreach($female in @($false,$true)){foreach($lv in @(1,10.99,21)){foreach($st in @(0,.25,1)){
  Set-LevelContext $female $lv $st 2 0
  $garments.Add([ordered]@{female=$female;level=[single]$lv;stamina=[single]$st;layers=(Clothing-Snapshot).layers;factors=(Level-Factors)})
 }}}
}
$dig=[Collections.Generic.List[object]]::new();$miner=New-Blank 'Game.ComponentMiner';$minerInfo=New-Blank 'Game.SubsystemGameInfo';Set-Property $minerInfo 'WorldSettings' $levelSettings;Set-Field $miner 'm_subsystemGameInfo' $minerInfo;Set-Property $miner 'ComponentPlayer' $levelPlayer
foreach($lv in @(1,5,10,21)){Set-LevelContext $false $lv 1 2 0;Set-Property $level 'StrengthFactor' ([single]$level.CalculateStrengthFactor($null));Set-Property $levelPlayer 'ComponentLevel' $level
 foreach($target in @(1,2,3,9,15)){foreach($tool in @(0,29,38)){$duration=$miner.GetType().GetMethod('CalculateDigTime',$flags).Invoke($miner,@([int]$target,[int]$tool));$dig.Add(@($lv,$target,$tool,$(if([single]::IsPositiveInfinity($duration)){$null}else{$duration})))}}
}
$doc=[ordered]@{format='LEVEL24/1';assemblies=$hashes;scope='Actual four ComponentLevel.Calculate*Factor methods; original clothing and disease getters; original saturating Stamina setter. Full sex/mode/level/stamina/disease cross product plus every garment and ordered ensembles. Actual CalculateDigTime with original strength result. Infinity encoded null in resilience and dig columns. No original method patched; no rendered/device output claim.';rows=$rows;garments=$garments;dig=$dig}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 16 -Compress))
$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();rows=$rows.Count;garments=$garments.Count}) -Depth 10))
