[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/footsteps24'),[switch]$SetupOnly)
$footstepsSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Setup-Footsteps([int]$seed=42,[bool]$player=$true){
 Setup-MaterialAudio $seed ($seed+17)
 $script:footCreature=New-Blank $(if($player){'Game.ComponentPlayer'}else{'Game.ComponentCreature'})
 $script:footLocomotion=New-ObjectOf 'Game.ComponentLocomotion'
 $script:footVital=New-Blank 'Game.ComponentVitalStats'
 $script:footSounds=New-ObjectOf 'Game.ComponentCreatureSounds'
 $script:footModel=New-ObjectOf 'Game.ComponentHumanModel'
 $script:footHealth=New-Blank 'Game.ComponentHealth';Set-Property $footHealth 'Health' ([single]1)
 $custom=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'))
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$values.Add('CustomFootstepSounds',$custom);Set-Field $footSounds 'm_valuesDictionary' $values
 Set-Field $footSounds 'm_subsystemSoundMaterials' $materialAudio;Set-Field $footSounds 'm_componentCreature' $footCreature
 Set-Property $footCreature 'ComponentBody' $body;Set-Property $footCreature 'ComponentLocomotion' $footLocomotion;Set-Property $footCreature 'ComponentCreatureSounds' $footSounds;Set-Property $footCreature 'ComponentCreatureModel' $footModel;Set-Property $footCreature 'ComponentHealth' $footHealth
 if($player){Set-Property $footCreature 'ComponentVitalStats' $footVital}
 Set-Field $footModel 'm_componentCreature' $footCreature;Set-Field $footModel 'm_subsystemTime' $clock;Set-Field $footModel 'm_walkAnimationSpeed' ([single]0.48)
 $noise=New-ObjectOf 'Game.SubsystemNoise';Set-Field $noise 'm_subsystemBodies' (New-ObjectOf 'Game.SubsystemBodies');Set-Field $footModel 'm_subsystemNoise' $noise
 $script:footCustom=$custom
}
function Footstep-Context($c){
 $body.Position=Vec3 $c.position[0] $c.position[1] $c.position[2]
 Set-Property $body 'StandingOnValue' $(if($null-ne$c.standing){[Nullable[int]][int]$c.standing}else{$null})
 Set-Property $body 'ImmersionDepth' ([single]$c.depth);Set-Property $body 'ImmersionFluidBlock' $(if($c.fluid){$blocks[[int]$c.fluid]}else{$null})
 Set-Property $footLocomotion 'LadderValue' $(if($null-ne$c.ladder){[Nullable[int]][int]$c.ladder}else{$null})
 Set-Property $footVital 'Wetness' ([single]$c.wetness)
 $p=$body.Position;$x=[int][Math]::Floor($p.X);$y=[int][Math]::Floor([single]($p.Y+[single]0.1));$z=[int][Math]::Floor($p.Z)
 $exTerrain.SetCellValueFast($x,$y,$z,[int]$c.cell)
 $footCustom.Clear();if($c.custom){$footCustom.Add('Stone',[string]$c.custom)}
}
if($footstepsSetupOnly){return}
$contexts=@();foreach($value in @(0,2,3,6,7,8,9,12,15,18,46,59,60,61,62,72,104,127,131,207,256,(21-bor(17-shl14)))){
 foreach($standing in @($null,3,21)){foreach($wet in @(0,.0001,.25,.5,1)){
  $contexts+=@{position=@(.5,65,.5);cell=$value;standing=$standing;wetness=$wet;depth=0;fluid=0;ladder=$null;custom='';player=$true}
 }}
}
foreach($fluid in @(0,18,92)){foreach($depth in @(0,.2,.200001,1)){foreach($ladder in @($null,59,60,(59-bor(3-shl14)))){
 $contexts+=@{position=@(-.0001,65.9,-1.01);cell=12;standing=3;wetness=.75;depth=$depth;fluid=$fluid;ladder=$ladder;custom='';player=$true}
}}}
foreach($custom in @('Audio/Footsteps/Wood','Audio/Footsteps/Missing')){foreach($player in @($false,$true)){
 $contexts+=@{position=@(.5,65,.5);cell=3;standing=21;wetness=1;depth=0;fluid=0;ladder=$null;custom=$custom;player=$player}
}}
$output=@();foreach($seed in @(0,42,-9217)){
 foreach($player in @($true,$false)){
  Setup-Footsteps $seed $player
  foreach($c in $contexts|Where-Object{$_.player-eq$player}){foreach($loudness in @(0,.5,1,2)){
   Footstep-Context $c
   $listeners=Read-Field $exAudio 'm_listenerPositions';$listeners.Clear();$listener=$body.Position+(Vec3 3 4 0);$listeners.Add($listener)
   (Read-Field $exAudio 'm_queuedSounds').Clear();Set-Field $clock 'm_gameTime' ([double]12.5)
   $pitchBefore=(Read-Field $materialAudio 'm_random').State;$clipBefore=(Read-Field $exAudio 'm_random').State
   $name=$materialAudio.GetFootstepSoundMaterialName($footCreature);$result=$materialAudio.PlayFootstepSound($footCreature,[single]$loudness)
   $output+=,[ordered]@{seed=$seed;player=$player;context=[ordered]@{position=$c.position;cell=$c.cell;standing=$c.standing;wetness=$c.wetness;depth=$c.depth;fluid=$c.fluid;ladder=$c.ladder;custom=$c.custom};loudness=[single]$loudness;listener=(V $listener);material=$name;result=$result;pitch_before=$pitchBefore;clip_before=$clipBefore;pitch_after=(Read-Field $materialAudio 'm_random').State;clip_after=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)}
  }}
 }
 Write-Host "Executed original footsteps seed $seed"
}
$traces=@();foreach($case in @(
 @{name='walk';velocity=@(0,0,3)},@{name='slow-threshold';velocity=@(.5,0,0)},@{name='over-threshold';velocity=@(.500001,0,0)},@{name='standing-platform';velocity=@(3,0,0);standing_velocity=@(3,0,0)},@{name='platform-relative';velocity=@(3,0,0);standing_velocity=@(-3,0,0)},@{name='ladder-vertical';velocity=@(0,2,0);ladder=59},@{name='creative-fly';velocity=@(0,0,8);fly=$true},@{name='air-no-material';velocity=@(0,2,3);empty=$true},@{name='slip-overrides';velocity=@(0,0,0);slip=3},@{name='large-delta';velocity=@(0,0,30);dt=.6},@{name='exact-integer';velocity=@(0,0,6.25);dt=1},@{name='stop-and-resume';velocity=@(0,0,3);stop=$true}
)){
 Setup-Footsteps
 (Read-Field $exAudio 'm_listenerPositions').Clear()
 $frames=@();$dt=if($case.ContainsKey('dt')){[single]$case.dt}else{[single](1./30.)};$time=[double]0
 for($tick=1;$tick-le120;$tick++){
  $time += [double]$dt;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt
  $velocity=if($case.stop-and$tick-ge40-and$tick-le60){@(0,0,0)}else{$case.velocity};$standingVelocity=if($case.standing_velocity){$case.standing_velocity}else{@(0,0,0)}
  $c=@{position=@(.5,65,.5);cell=0;standing=$(if($case.empty){$null}else{3});wetness=0;depth=0;fluid=0;ladder=$case.ladder}
  Footstep-Context $c;$body.Velocity=Vec3 $velocity[0] $velocity[1] $velocity[2];Set-Property $body 'StandingOnVelocity' (Vec3 $standingVelocity[0] $standingVelocity[1] $standingVelocity[2]);Set-Property $footLocomotion 'IsCreativeFlyEnabled' ([bool]$case.fly);Set-Property $footLocomotion 'SlipSpeed' $(if($case.ContainsKey('slip')){[Nullable[single]][single]$case.slip}else{$null})
  (Read-Field $exAudio 'm_queuedSounds').Clear();$footModel.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;dt=$dt;velocity=(V $body.Velocity);standing_velocity=(V $body.StandingOnVelocity);ladder=($null-ne$case.ladder);flying=[bool]$case.fly;slip=$case.slip;material_present=(!$case.empty);phase=(Read-Field $footModel 'm_footstepsPhase');movement=$footModel.MovementAnimationPhase;sounds=(Queued-Sounds)}
 }
 $traces+=,[ordered]@{name=$case.name;speed=(Read-Field $footModel 'm_walkAnimationSpeed');frames=$frames};Write-Host "Executed original HumanModel.Update $($case.name)"
}
$hashes['Database.xml']=(Get-FileHash (Join-Path $root 'assets/imported/Database.xml')).Hash.ToLowerInvariant()
$doc=[ordered]@{format='FOOTSTEPS24/1';assemblies=$hashes;scope='Unmodified GetFootstepSoundMaterialName/PlayFootstepSound and ComponentHumanModel.Update. Actual material dictionaries/content listing; initialized plain dependencies, empty noise recipient list, no mounts/row/attack/look orders. No source device playback or complete human animation claim.';cases=$output;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='FOOTSTEPS24/1';assemblies=$hashes;cases=$output.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
