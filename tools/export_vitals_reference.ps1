[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/vitals24'),[switch]$Probe)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_clothing_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_clothing.ps1')
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly -ReuseSetup
. (Join-Path $PSScriptRoot 'reference_vitals.ps1')
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
$scene=@{name='open';boxes=,@(-4,64,-4,4,64,4,3);temperature=12;humidity=12;rain=0;season=0}
Setup-Vitals $scene
if($Probe){
 Set-VitalTime 0 1
 $vitals.GetType().GetMethod('UpdateTemperature',$flags).Invoke($vitals,@())|Out-Null
 Set-Property $clothingBody 'ImmersionFactor' ([single]0.5);Set-Property $clothingBody 'ImmersionFluidBlock' $blocks[18]
 $vitals.GetType().GetMethod('UpdateWetness',$flags).Invoke($vitals,@())|Out-Null
 ConvertTo-Json -InputObject (Vital-Snapshot) -Depth 12
 return
}
$temperatureMethod=$vitals.GetType().GetMethod('UpdateTemperature',$flags);$wetMethod=$vitals.GetType().GetMethod('UpdateWetness',$flags)
function Clear-VitalMessages { (Read-Field $clothingMessages 'm_messages').Clear();$clothingMessages.Children.Clear() }
$vitalGarments=$game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null)
function Put-VitalClothes($values){foreach($slot in 0..3){$vs=[int[]]@($values|Where-Object{[int]$vitalGarments[(($_-shr14)-band255)].Slot-eq$slot});$clothingType.GetMethod('SetClothes').Invoke($clothing,@([Enum]::ToObject($slotType,$slot),$vs))|Out-Null}}
function Vital-SceneRecord($s){return [ordered]@{name=$s.name;boxes=$s.boxes;temperature=$s.temperature;humidity=$s.humidity;rain=$s.rain;season=$s.season;sky=$(if($s.ContainsKey('sky')){$s.sky}else{1})}}
$wetCases=@()
foreach($kind in @('water_cycle','rain','roof_rain','snow','dry_desert','magma_ignored','threshold_immersion','dry_8','dry_above8','dry_16','dry_above16','dry_24','dry_above24')){
 $wetScene=@{name=$kind;boxes=,@(-4,64,-4,4,64,4,3);temperature=12;humidity=12;rain=0;season=0}
 if($kind-in@('rain','roof_rain','snow','dry_desert')){$wetScene.rain=1}
 if($kind-eq'roof_rain'){$wetScene.boxes+=,@(-1,70,-1,1,70,1,3)}
 if($kind-eq'snow'){$wetScene.temperature=0;$wetScene.season=-4}
 if($kind-eq'dry_desert'){$wetScene.temperature=15;$wetScene.humidity=0}
 foreach($mode in @('Survival','Creative')){
  $initial=[single]$(if($kind.StartsWith('dry_')){1}else{0});Setup-Vitals $wetScene $mode 12 $initial
  $dt=[single](1.0/30.0);$frames=@();$target=[single]12
  switch($kind){'dry_8'{$target=8}'dry_above8'{$target=[single]8.001}'dry_16'{$target=16}'dry_above16'{$target=[single]16.001}'dry_24'{$target=24}'dry_above24'{$target=[single]24.001}}
  Set-Field $vitals 'm_targetTemperature' $target
  for($tick=0;$tick-lt$(if($kind.StartsWith('dry_')){5701}else{1201});$tick++){
   Clear-VitalMessages;$time=[double]$tick*[double]$dt;Set-VitalTime $time $dt
   $immersion=[single]0;$fluid=0
   if($kind-eq'water_cycle'-and$tick-lt150){$immersion=[single]0.75;$fluid=18}
   if($kind-eq'magma_ignored'){$immersion=[single]1;$fluid=92}
   if($kind-eq'threshold_immersion'){$immersion=[single]$(if($tick-lt300){0.2}elseif($tick-lt600){0.20001}else{0.5});$fluid=18}
   Set-Property $clothingBody 'ImmersionFactor' $immersion;Set-Property $clothingBody 'ImmersionFluidBlock' $(if($fluid){$blocks[$fluid]}else{$null})
   $precip=$weather.GetPrecipitationShaftInfo(0,0)
   $wetMethod.Invoke($vitals,@())|Out-Null
   # Keep every early threshold/callback frame, then sample long drying trajectories.
   if($tick-le180-or$tick%30-eq0-or$tick-ge5698-or(Read-Field $clothingMessages 'm_messages').Count-gt0){$frames+=,[ordered]@{tick=$tick;time=$time;immersion=$immersion;fluid=$fluid;precipitation=@([int]$precip.Type,$precip.Intensity,$precip.YLimit);state=(Vital-Snapshot)}}
  }
  $wetCases+=,[ordered]@{name=$kind;mode=$mode;dt=$dt;ticks=$tick;initial=$initial;target=$target;scene=(Vital-SceneRecord $wetScene);frames=$frames};Write-Host "Exported original wetness $kind $mode"
 }
}
$temperatureCases=@();$fractionalCases=@();$clothes=@(@{name='naked';values=@()},@{name='fur';values=@(18,6,7,26,8)|ForEach-Object{203-bor($_-shl14)}})
$scenes=@(
 @{name='open_day';boxes=,@(-4,64,-4,4,64,4,3);temperature=12;humidity=12;rain=0;season=0},
 @{name='warm_day';boxes=,@(-4,64,-4,4,64,4,3);temperature=15;humidity=0;rain=0;season=0},
 @{name='winter';boxes=,@(-4,64,-4,4,64,4,3);temperature=0;humidity=12;rain=0;season=-24;sky=0},
 @{name='water';boxes=@(@(-4,64,-4,4,64,4,3),@(0,65,0,0,65,0,18));temperature=0;humidity=12;rain=0;season=-24;sky=0},
 @{name='magma';boxes=@(@(-3,64,-3,3,69,3,3),@(-2,65,-2,2,68,2,0),@(1,65,0,1,65,0,92));temperature=15;humidity=12;rain=0;season=0}
)
foreach($case in $scenes){foreach($dress in $clothes){foreach($wet in @(0,1)){foreach($mode in @('Survival','Challenging','Creative')){
 Setup-Vitals $case $mode 12 ([single]$wet);Put-VitalClothes $dress.values
 $frames=@();$dt=[single]1
 # One-second windows always cross the one-second hash-offset meter event,
 # preserving actual original calls without exporting process-specific object hashes.
 foreach($tick in 0..330){
  Clear-VitalMessages;Set-VitalTime ([double]$tick) $dt
  $vitalOverlays.BlackoutFactor=[single]0;$vitalOverlays.IceFactor=[single]0;$vitalOverlays.FloatingMessage=$null;$vitalOverlays.FloatingMessageFactor=[single]0
  $temperatureMethod.Invoke($vitals,@())|Out-Null
  $frames+=,[ordered]@{time=[double]$tick;state=(Vital-Snapshot)}
 }
 $temperatureCases+=,[ordered]@{name="$($case.name)_$($dress.name)_wet$wet";mode=$mode;wet=[single]$wet;clothes=$dress.values;scene=(Vital-SceneRecord $case);dt=$dt;frames=$frames}
 Write-Host "Exported original body temperature $($case.name) $($dress.name) wet=$wet $mode"
 $fractional=($mode-eq'Challenging'-and$dress.name-eq'naked'-and$wet-eq0-and$case.name-in@('winter','magma'))-or($mode-eq'Survival'-and$dress.name-eq'fur'-and$case.name-in@('winter','magma'))-or($mode-eq'Survival'-and$dress.name-eq'naked'-and$wet-eq0-and$case.name-eq'water')-or($mode-eq'Creative'-and$dress.name-eq'naked'-and$wet-eq1-and$case.name-eq'winter')
 if($fractional){
  Setup-Vitals $case $mode 12 ([single]$wet);Put-VitalClothes $dress.values
  Clear-VitalMessages;Set-VitalTime 0 ([single]1);$temperatureMethod.Invoke($vitals,@())|Out-Null
  $initial=[ordered]@{time=[double]0;state=(Vital-Snapshot)};$frames=@();$dt=[single](1.0/30.0)
  foreach($tick in 1..1200){
   Clear-VitalMessages;$time=[double]$tick*[double]$dt;Set-VitalTime $time $dt
   $vitalOverlays.BlackoutFactor=[single]0;$vitalOverlays.IceFactor=[single]0
   $temperatureMethod.Invoke($vitals,@())|Out-Null;$frames+=,[ordered]@{time=$time;state=(Vital-Snapshot)}
  }
  $fractionalCases+=,[ordered]@{name="$($case.name)_$($dress.name)_wet$wet";mode=$mode;wet=[single]$wet;clothes=$dress.values;scene=(Vital-SceneRecord $case);dt=$dt;initial=$initial;frames=$frames}
  Write-Host "Exported original fractional temperature $($case.name) $($dress.name) wet=$wet $mode"
 }
}}}}
$doc=[ordered]@{format='VITALS24/1';assemblies=$hashes;scope='Unmodified ComponentVitalStats.UpdateWetness/UpdateTemperature, actual weather/meter calculation, health injury, message widget and queued delegates. GUI events captured per frame; existing messages cleared before each frame. CPU placeholder atlas subtextures identify bar selection. Audio device output disabled via SoundsVolume=0; moan RNG/time retained. Injury uses non-player creature dependency, excluding player-stat persistence. Wetness executes every tick; long captures sampled. Main body temperature uses dt=1 so each window crosses the hash-offset query event. Fractional cases warm the cache through one actual dt=1 update, then run the actual method at 30 Hz in static scenes: hash-offset requery timing cannot alter the constant cached environment.';wetness=$wetCases;temperature=$temperatureCases;fractional=$fractionalCases}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();wetness_cases=$wetCases.Count;wetness_ticks=($wetCases|ForEach-Object{$_.ticks}|Measure-Object -Sum).Sum;temperature_cases=$temperatureCases.Count;temperature_frames=($temperatureCases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
