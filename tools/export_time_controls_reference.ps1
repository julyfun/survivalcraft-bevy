[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/time-controls-reference'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$info=New-ObjectOf 'Game.SubsystemGameInfo';$settings=New-ObjectOf 'Game.WorldSettings';$seasons=New-ObjectOf 'Game.SubsystemSeasons';$tod=New-ObjectOf 'Game.SubsystemTimeOfDay'
Set-Property $info 'WorldSettings' $settings;Set-Field $seasons 'm_subsystemGameInfo' $info
$project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
foreach($s in @($info,$seasons)){$subs.Add($s);Set-Field $s 'm_project' $project};Set-Field $project 'm_subsystems' $subs;Set-Field $tod 'm_project' $project
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location,$entities.Location) -TypeDefinition @"
using Game;using Engine;
public static class ReferenceTimeButton {
 public static float[] Distances(SubsystemTimeOfDay t){return new[]{IntervalUtils.Interval(t.TimeOfDay,t.Middawn),IntervalUtils.Interval(t.TimeOfDay,t.Midday),IntervalUtils.Interval(t.TimeOfDay,t.Middusk),IntervalUtils.Interval(t.TimeOfDay,t.Midnight)};}
 public static float Minimum(float[] d){return MathUtils.Min(d[0],d[1],d[2],d[3]);}
}
"@
function Reload-Time([single]$year,[double]$offset){$settings.TimeOfYear=$year;$values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$values['TimeOfDayOffset']=$offset;$tod.GetType().GetMethod('Load',$flags).Invoke($tod,(,$values))|Out-Null}
function Row([single]$year,[double]$offset,[double]$elapsed){
 Reload-Time $year $offset;Set-Property $info 'TotalElapsedGameTime' $elapsed
 $before=$tod.TimeOfDay;$distances=[ReferenceTimeButton]::Distances($tod);$minimum=[ReferenceTimeButton]::Minimum($distances);$index=[Array]::IndexOf($distances,$minimum)
 $tod.TimeOfDayOffset+=[double]$minimum
 return [ordered]@{year=$year;offset=$offset;elapsed=$elapsed;time_before=$before;period=@('Dawn','Noon','Dusk','Midnight')[$index];delta=$minimum;offset_after=$tod.TimeOfDayOffset;time_after=$tod.TimeOfDay}
}
$rows=@();foreach($year in @(0,0.125,0.5,0.875)){
 foreach($offset in @(-0.3,0,0.4)){foreach($elapsed in @(0,60,300,599.9,900,1200.25)){$rows+=,(Row $year $offset $elapsed)}}
 Reload-Time $year 0;$midpoints=@($tod.Middawn,$tod.Midday,$tod.Middusk,$tod.Midnight);$start=$tod.DayStart
 foreach($midpoint in $midpoints){foreach($epsilon in @(-0.001,0,0.001)){$elapsed=([double]$midpoint-[double]$start)*1200.+$epsilon;if($elapsed-lt0){$elapsed+=1200.};$rows+=,(Row $year 0 $elapsed)}}
}
$doc=[ordered]@{scope='Unmodified original TimeOfDay.Load/getters, IntervalUtils.Interval and MathUtils.Min. Branch priority follows ComponentGui.HandleInput; this is not a physical GUI click capture.';cases=$rows}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 12 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$rows.Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
