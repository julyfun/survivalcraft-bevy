[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/calendar24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$info=New-ObjectOf 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$seasons=New-ObjectOf 'Game.SubsystemSeasons';$tod=New-ObjectOf 'Game.SubsystemTimeOfDay'
Set-Property $info 'WorldSettings' $settings;Set-Field $info 'm_subsystemTime' $clock;Set-Field $seasons 'm_subsystemGameInfo' $info
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
foreach($s in @($info,$seasons,$viewSky,$exBehaviors,$exSub)){$subs.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $subs;Set-Field $tod 'm_project' $project
$updater=[Activator]::CreateInstance($game.GetType('Game.TerrainUpdater'),@($exSub));$temperatureCurve=Read-Field $updater 'TemperatureCurve';$humidityCurve=Read-Field $updater 'HumidityCurve'
Set-SkyField 'm_subsystemTimeOfDay' $tod
$skyCalculation=$viewSky.GetType().GetMethod('CalculateLightIntensity',$flags).CreateDelegate([Func[single,single]],$viewSky)
$moonCalculation=$viewSky.GetType().GetMethod('UpdateMoonPhase',$flags).CreateDelegate([Action],$viewSky)
function Reload-Time([double]$offset=0){
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$values['TimeOfDayOffset']=$offset
 $tod.GetType().GetMethod('Load',$flags).Invoke($tod,(,$values))|Out-Null
}
function Snapshot-Calendar {
 $seasons.Update([single]0);$moonCalculation.Invoke()
 $temperature=[single]$temperatureCurve.GetType().GetMethod('Sample').Invoke($temperatureCurve,@([single]$settings.TimeOfYear));$humidity=[single]$humidityCurve.GetType().GetMethod('Sample').Invoke($humidityCurve,@([single]$settings.TimeOfYear))
 return [ordered]@{year=$settings.TimeOfYear;season=[int]$seasons.Season;time_of_season=$seasons.TimeOfSeason;name=$game.GetType('Game.SubsystemSeasons').GetMethod('GetTimeOfYearName',$sf).Invoke($null,@([single]$settings.TimeOfYear));season_temperature=[int][Math]::Round($temperature);season_humidity=[int][Math]::Round($humidity);day=$tod.Day;time_of_day=$tod.TimeOfDay;sky=$skyCalculation.Invoke([single]$tod.TimeOfDay);moon=$viewSky.MoonPhase;starts=@($tod.DawnStart,$tod.DayStart,$tod.DuskStart,$tod.NightStart);offset=$tod.TimeOfDayOffset;mode=[int]$settings.TimeOfDayMode;time_enabled=$tod.TimeOfDayEnabled}
}
$grid=@();foreach($i in 0..512){$settings.TimeOfYear=[single]($i/512.);Reload-Time;$grid+=,(Snapshot-Calendar)}
$lookups=@();foreach($year in @(0,0.125,0.25,0.375,0.5,0.625,0.75,0.875,0.99999)){
 $settings.TimeOfYear=[single]$year
 foreach($offset in @(0,-0.3,0.4)){Reload-Time $offset;foreach($enabled in @($true,$false)){$tod.TimeOfDayEnabled=$enabled;foreach($mode in 0..4){$settings.TimeOfDayMode=[Enum]::ToObject($game.GetType('Game.TimeOfDayMode'),$mode);foreach($elapsed in @(0,60,300,599.9,900,1200.25,2400)){
  Set-Property $info 'TotalElapsedGameTime' ([double]$elapsed);$lookups+=,[ordered]@{elapsed=$elapsed;state=(Snapshot-Calendar)}
 }}}}
}
$traces=@()
foreach($case in @(
 @{name='natural_30hz';year=[single]0.125;days=[single]24;changing=$true;dt=[single](1./30);ticks=900;event=$false},
 @{name='two_years_float_accumulation';year=[single]0.125;days=[single]24;changing=$true;dt=[single]10;ticks=5761;event=$true},
 @{name='short_year';year=[single]0.125;days=[single]1;changing=$true;dt=[single]10;ticks=241;event=$true},
 @{name='winter';year=[single]0.625;days=[single]24;changing=$true;dt=[single]10;ticks=100;event=$true},
 @{name='fixed_season';year=[single]0.375;days=[single]24;changing=$false;dt=[single]10;ticks=100;event=$true},
 @{name='paused';year=[single]0.875;days=[single]24;changing=$true;dt=[single]0;ticks=100;event=$false}
)){
 $settings.TimeOfYear=$case.year;$settings.YearDays=$case.days;$settings.AreSeasonsChanging=$case.changing;$settings.TimeOfDayMode=[Enum]::ToObject($game.GetType('Game.TimeOfDayMode'),0);$tod.TimeOfDayEnabled=$true;Set-Property $info 'TotalElapsedGameTime' ([double]0);Set-Field $info 'm_lastTotalElapsedGameTime' $null;Reload-Time
 $frames=@()
 for($i=0;$i-lt$case.ticks;$i++){
  # Long traces force the actual periodic event using a controlled session clock
  # at 5s; the cumulative world clock still advances through two full years.
  # Keeping GameTime below 600 also excludes unrelated telemetry in original Update.
  $gameTime=if($case.event){[double]5}else{[double]($i+1)*$case.dt}
  Set-Field $clock 'm_gameTime' $gameTime;Set-Field $clock 'm_gameTimeDelta' $case.dt;$info.Update($case.dt)
  $frames+=,[ordered]@{game_time=$gameTime;elapsed=$info.TotalElapsedGameTime;state=(Snapshot-Calendar)}
 }
 $traces+=,[ordered]@{name=$case.name;initial_year=$case.year;year_days=$case.days;changing=$case.changing;dt=$case.dt;frames=$frames};Write-Host "Captured original calendar $($case.name)"
}
$cached=@();$settings.TimeOfYear=[single]0.125;Reload-Time;$settings.TimeOfYear=[single]0.625
foreach($elapsed in @(0,300,479.9,480,600,900)){Set-Property $info 'TotalElapsedGameTime' ([double]$elapsed);$cached+=,[ordered]@{elapsed=$elapsed;before_reload=(Snapshot-Calendar)};Reload-Time;$cached[-1]['after_reload']=Snapshot-Calendar;$settings.TimeOfYear=[single]0.125;Reload-Time;$settings.TimeOfYear=[single]0.625}
$updater.Dispose()
$doc=[ordered]@{format='CALENDAR24/1';assemblies=$hashes;scope='Actual GameInfo.Update, Seasons.Update/name, TimeOfDay.Load/getters and Sky intensity/moon methods. Actual constructed TerrainUpdater FloatCurve samples. Controlled dependencies, no patched game methods; long event traces control GameTime=5s to exercise real periodic predicate while excluding telemetry; not a full-world simulation.';grid=$grid;lookups=$lookups;traces=$traces;cached=$cached}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();grid=$grid.Count;lookups=$lookups.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;reload_pairs=$cached.Count}) -Depth 10))
