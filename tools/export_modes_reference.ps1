[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/modes24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$type=$game.GetType('Game.WorldSettings');$vd=$entities.GetType('TemplatesDatabase.ValuesDictionary');$enum=$game.GetType('Game.GameMode')
function Settings-Row($s){[ordered]@{name=$s.Name;mode=$s.GameMode.ToString();original_serialization_version=$s.OriginalSerializationVersion;adventure_respawn=$s.IsAdventureRespawnAllowed;survival_mechanics=$s.AreAdventureSurvivalMechanicsEnabled;friendly_fire=$s.IsFriendlyFireEnabled}}
$defaults=Settings-Row (New-ObjectOf 'Game.WorldSettings')
$values=[Activator]::CreateInstance($vd);$values.SetValue('WorldName','Test');$loaded=New-ObjectOf 'Game.WorldSettings';$loaded.Load($values)
$loadDefaults=Settings-Row $loaded
$roundtrips=@();foreach($mode in [Enum]::GetValues($enum)){foreach($bits in 0..7){
 $s=New-ObjectOf 'Game.WorldSettings';$s.Name='World 42';$s.OriginalSerializationVersion='2.4';$s.GameMode=$mode;$s.IsAdventureRespawnAllowed=($bits-band1)-ne0;$s.AreAdventureSurvivalMechanicsEnabled=($bits-band2)-ne0;$s.IsFriendlyFireEnabled=($bits-band4)-ne0
 $values=[Activator]::CreateInstance($vd);$s.Save($values,$false);$loaded=New-ObjectOf 'Game.WorldSettings';$loaded.Load($values);$roundtrips+=,(Settings-Row $loaded)
}}
$names=@('','A','1','World 42','abcdefghijklmn','abcdefghijklmno',' a','a ','a-b','中文','a中b',"a`tb",'😀','é','A  B');foreach($char in 0..127){$names+=('A'+[char]$char+'B');$names+=([string][char]$char)}
$validate=$game.GetType('Game.WorldsManager').GetMethod('ValidateWorldName',$sf);$nameRows=@();foreach($name in $names){$nameRows+=,[ordered]@{name=$name;valid=[bool]$validate.Invoke($null,@([string]$name))}}
$settings=New-ObjectOf 'Game.WorldSettings';$info=New-Blank 'Game.SubsystemGameInfo';Set-Property $info 'WorldSettings' $settings
$miner=New-ObjectOf 'Game.ComponentMiner';$player=New-Blank 'Game.ComponentPlayer';$level=New-Blank 'Game.ComponentLevel';$pd=New-Blank 'Game.PlayerData'
Set-Property $player 'ComponentLevel' $level;Set-Property $player 'PlayerData' $pd;Set-Property $miner 'ComponentPlayer' $player;Set-Field $miner 'm_subsystemGameInfo' $info
$dig=$miner.GetType().GetMethod('CalculateDigTime',$flags);$sufficient=$miner.GetType().GetMethod('IsLevelSufficientForTool',$flags)
$digRows=@();$levelRows=@();foreach($mode in 0..5){$settings.GameMode=[Enum]::ToObject($enum,$mode)
 foreach($strength in @(.8,1,1.25,2.5)){Set-Property $level 'StrengthFactor' ([single]$strength);foreach($target in @(1,2,3,9,15)){foreach($tool in @(0,21,36,37,38,39,40,41)){
  $time=[single]$dig.Invoke($miner,@([int]$target,[int]$tool));$digRows+=,@($mode,$target,$tool,[single]$strength,$(if([single]::IsPositiveInfinity($time)){$null}else{$time}))
 }}}
 foreach($mechanics in @($false,$true)){$settings.AreAdventureSurvivalMechanicsEnabled=$mechanics;foreach($lv in @(1,2,5,10,100)){$pd.Level=[single]$lv;foreach($tool in @(0,21,36,37,38,39,40,41,114)){
  $levelRows+=,@($mode,$mechanics,[single]$lv,$tool,[bool]$sufficient.Invoke($miner,@([int]$tool)))
 }}}
}
$result=[ordered]@{format='MODES24/1';assemblies=$hashes;scope='Actual unchanged WorldSettings constructor/Save/Load, WorldsManager.ValidateWorldName, ComponentMiner.CalculateDigTime/IsLevelSufficientForTool. Controlled non-graphical dependencies; death actions require separate PlayerData CIL and production runtime acceptance.';modes=@([Enum]::GetValues($enum)|ForEach-Object{,@($_.ToString(),[int]$_)});constructor=$defaults;load_defaults=$loadDefaults;roundtrips=$roundtrips;names=$nameRows;dig=$digRows;tool_levels=$levelRows}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $result -Depth 20 -Compress))
$manifest=[ordered]@{format='MODES24/1';names=$nameRows.Count;roundtrips=$roundtrips.Count;dig=$digRows.Count;tool_levels=$levelRows.Count;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest))
Write-Host (ConvertTo-Json -InputObject $manifest -Compress)
