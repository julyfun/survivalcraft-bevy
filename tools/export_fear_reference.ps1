[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/fear24'),[string]$PropertiesOutput)
$ErrorActionPreference='Stop'
$fearPropertiesOutput=$PropertiesOutput
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_behavior.ps1')
. (Join-Path $PSScriptRoot 'reference_combat.ps1')
. (Join-Path $PSScriptRoot 'reference_fear.ps1')
$profiles=[ordered]@{};$directories=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if(!$v.ContainsKey('CreatureSounds')){continue};$s=$v['CreatureSounds']
 $herd=$null;if($v.ContainsKey('HerdBehavior')){$herd=$v['HerdBehavior']}
 $profiles[$v.DatabaseObject.Name]=[ordered]@{run=$v.ContainsKey('RunAwayBehavior');herd=$(if($herd){[string]$herd['HerdName']}else{''});herd_range=$(if($herd){[single]$herd['HerdingRange']}else{0});pain=[string]$s['PainSound'];pain_minimum=[single]$s['PainSoundMinDistance'];attack=[string]$s['AttackSound'];attack_minimum=[single]$s['AttackSoundMinDistance']}
 foreach($dir in @([string]$s['PainSound'],[string]$s['AttackSound'])){if($dir-and!$directories.Contains($dir)){$directories[$dir]=@($listContent.Invoke($null,@($dir))|ForEach-Object{$_.Name})}}
}
$data=if($fearPropertiesOutput){$fearPropertiesOutput}else{Join-Path $root 'src/data/fear24.json'};$json=ConvertTo-Json -InputObject ([ordered]@{profiles=$profiles;directories=$directories}) -Depth 10 -Compress
if(!(Test-Path $data)-or[IO.File]::ReadAllText($data)-cne$json){[IO.File]::WriteAllText($data,$json)}
$scores=@();Setup-Fear
foreach($p in @(@(.5,65,.5),@(0,0,0),@(-2.25,89,3.75))){foreach($q in @(@(.5,65,.5),@(15.5,66.1,-12.5),@(-23.5,70.1,20.5))){foreach($context in @('plain','attacker','herd','noise','all','water')){
 $attacker=if($context-in@('attacker','all')){@(1.5,65,2.5)}else{$null};$herd=if($context-in@('herd','all')){@(-17.5,65,-14.5)}else{$null};$noise=if($context-in@('noise','all')){@(19.5,65,19.5)}else{$null};$contents=if($context-eq'water'){18}else{3}
 Set-Field $fear 'm_attacker' $(if($attacker){$fearAttacker}else{$null});$fearAttacker.Position=Vec3 1.5 65 2.5
 $args=[object[]]@((Vec3 $p[0] $p[1] $p[2]),(Vec3 $q[0] $q[1] $q[2]),$(if($herd){Vec3 $herd[0] $herd[1] $herd[2]}else{$null}),$(if($noise){Vec3 $noise[0] $noise[1] $noise[2]}else{$null}),[int]$contents)
 $score=$fear.GetType().GetMethod('ScoreSafePlace',$flags).Invoke($fear,$args)
 $scores+=,[ordered]@{position=$p;safe=$q;attacker=$attacker;herd=$herd;noise=$noise;contents=$contents;score=$score}
}}}
$destinations=@()
foreach($seed in @(0,1,42,9217)){foreach($kind in @('plain','attacker','noise','water','plants')){
 Setup-Fear $seed
 if($kind-eq'attacker'){$fear.RunAwayFrom($fearAttacker)}
 if($kind-eq'noise'){$fear.HearNoise($null,(Vec3 9 65 9),[single]1)}
 $cells=@();if($kind-in@('water','plants')){for($x=-25;$x-le25;$x++){for($z=-25;$z-le25;$z++){$value=if($kind-eq'water'-and$x-lt0){18}elseif($kind-eq'plants'){19}else{3};$height=if($kind-eq'plants'){65}else{64};$exTerrain.SetCellValueFast($x,$height,$z,$value);$cells+=,@($x,$height,$z,$value)}}}
 $before=(Read-Field $fear 'm_random').State;$point=$fear.GetType().GetMethod('FindSafePlace',$flags).Invoke($fear,@())
 $destinations+=,[ordered]@{seed=$seed;kind=$kind;position=(V $body.Position);attacker=$(if($kind-eq'attacker'){V $fearAttacker.Position}else{$null});noise=$(if($kind-eq'noise'){@(9,65,9)}else{$null});cells=$cells;before=$before;after=(Read-Field $fear 'm_random').State;destination=(V $point)}
}}
$traces=@()
foreach($case in @(@{name='attacker';seed=42},@{name='low-health';seed=1},@{name='noise';seed=7},@{name='far-forget';seed=0},@{name='attacker-death';seed=42},@{name='attacker-removed';seed=42},@{name='path-stuck';seed=42},@{name='path-arrival';seed=42},@{name='deactivate';seed=42},@{name='damage-no-attacker';seed=9217})){
 Setup-Fear $case.seed;$frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le750;$tick++){
  $time += [double]$dt;Behavior-FrameClock $time $dt $tick
  $active=$tick-ge3-and$tick-lt180-and$case.name-ne'far-forget';if($case.name-eq'deactivate'-and$tick-ge20){$active=$false}
  $fear.IsActive=$active;$health=[single]$(if($case.name-eq'low-health'){.32}else{1});$change=[single]$(if($case.name-eq'damage-no-attacker'-and$tick-eq2){-.1}else{0})
  Set-Property $footHealth 'Health' $health;Set-Property $footHealth 'HealthChange' $change
  $attacked=$tick-eq2-and$case.name-notin@('noise','damage-no-attacker')
  if($attacked){$fear.RunAwayFrom($fearAttacker)}
  if($case.name-eq'far-forget'){$fearAttacker.Position=Vec3 20.5 65 .5}
  $loudness=if($case.name-eq'noise'-and$tick-in@(1,2)){[single]$(if($tick-eq1){.9999}else{1})}else{$null}
  if($null-ne$loudness){$fear.HearNoise($null,(Vec3 9 65 9),$loudness)}
  if($tick-eq25-and$case.name-eq'attacker-death'){Set-Property $fearAttackerHealth 'Health' ([single]0)}
  if($tick-eq25-and$case.name-eq'attacker-removed'){Set-Field $fearAttackerEntity 'm_isAddedToProject' $false}
  if($tick-eq25-and$case.name-eq'path-stuck'){Set-Property $behaviorPath 'IsStuck' $true}
  if($tick-eq25-and$case.name-eq'path-arrival'){$behaviorPath.SetDestination($null,[single]0,[single]0,0,$false,$false,$false,$null)}
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $fear.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;active=$active;health=$health;change=$change;attacked=$attacked;loudness=$loudness;attacker_position=(V $fearAttacker.Position);attacker_alive=($fearAttackerHealth.Health-gt0);attacker_added=$fearAttackerEntity.IsAddedToProject;path_stuck=$behaviorPath.IsStuck;state=(Fear-State)}
 }
 $traces+=,[ordered]@{case=(Ordered-NavCase $case);frames=$frames};Write-Host "Executed original RunAway $($case.name)"
}
$doc=[ordered]@{format='FEAR24/1';assemblies=$hashes;scope='Actual unmodified RunAwayFrom/HearNoise/Update/ScoreSafePlace/FindSafePlace. Declared selector activation, health and path contexts; body/path integration is separate production proof. Original constructor seeds, existing Cow sounds and fixed simulation frame clock. No chase/feeding or framebuffer claim.';scores=$scores;destinations=$destinations;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;scores=$scores.Count;destinations=$destinations.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
