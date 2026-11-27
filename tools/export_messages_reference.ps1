[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/messages24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_clothing_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_clothing.ps1')
$game.GetType('Game.SettingsManager').GetProperty('SoundsVolume',$sf).SetValue($null,[single]0)
$clockType=$engine.GetType('Engine.Time');$white=$engine.GetType('Engine.Color').GetField('White',$sf).GetValue($null)
$cases=@(
 [ordered]@{name='blinking';ops=@([ordered]@{at=0;text='You are completely wet';blink=$true})},
 [ordered]@{name='quiet';ops=@([ordered]@{at=0;text='You feel a bit chilly';blink=$false})},
 [ordered]@{name='multiline';ops=@([ordered]@{at=0;text="one`ntwo`nthree`nfour`nfive`nsix";blink=$false})},
 [ordered]@{name='quiet_replaced';ops=@([ordered]@{at=0;text='a';blink=$false},[ordered]@{at=1;text='b';blink=$false},[ordered]@{at=1.5;text='c';blink=$true})},
 [ordered]@{name='maximum_three';ops=@([ordered]@{at=0;text='a';blink=$true},[ordered]@{at=0.5;text='b';blink=$true},[ordered]@{at=1;text='c';blink=$true},[ordered]@{at=1.5;text='d';blink=$true})},
 [ordered]@{name='reverse_prune';ops=@([ordered]@{at=0;text='a';blink=$true},[ordered]@{at=0;text='b';blink=$false},[ordered]@{at=0;text='c';blink=$true},[ordered]@{at=0;text='d';blink=$true})},
 [ordered]@{name='empty';ops=@([ordered]@{at=0;text='';blink=$true})}
)
$output=@()
foreach($case in $cases){
 Setup-ClothingDynamics;$frames=@();$op=0
 foreach($tick in 0..180){
  $time=[double]$tick*0.05;$clockType.GetProperty('FrameStartTime',$sf).SetValue($null,$time)
  while($op-lt$case.ops.Count-and$case.ops[$op].at-le$time){$v=$case.ops[$op];$clothingMessages.DisplayMessage([string]$v.text,$white,[bool]$v.blink);$op++}
  $clothingMessages.Update();$state=@()
  foreach($m in (Read-Field $clothingMessages 'm_messages')){$state+=,[ordered]@{text=$m.LabelWidget.Text;blinking=$m.Blinking;start=$m.StartTime;duration=$m.Duration;shade=[int]$m.LabelWidget.Color.A}}
  $frames+=,[ordered]@{time=$time;messages=$state}
 }
 $output+=,[ordered]@{name=$case.name;ops=$case.ops;frames=$frames};Write-Host "Exported original MessageWidget $($case.name)"
}
$hashes['Widgets/MessageWidget.xml']=(Get-FileHash (Join-Path $root 'assets/imported/Widgets/MessageWidget.xml')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='MESSAGES24/1';assemblies=$hashes;scope='Unmodified MessageWidget.DisplayMessage/Update, actual LabelWidget text/color and Engine.Time clock. CPU-only placeholder font avoids GPU layout; no rendering or glyph-position claim.';cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 20 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$output.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
