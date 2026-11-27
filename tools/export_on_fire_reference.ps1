[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/onfire24'),[switch]$SetupOnly)
$ErrorActionPreference='Stop'
$onFireSetupOnly=$SetupOnly
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
function V($p){return ,@($p.X,$p.Y,$p.Z)}
function Load-OnFire([single]$duration){
 $script:on=New-ObjectOf 'Game.ComponentOnFire';Set-Field $on 'm_entity' $entity
 (Read-Field $entity 'm_components').Add($on)
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$values.SetValue('FireDuration',$duration)
 $a=[object[]]::new(2);$a[0]=$values;$a[1]=$null;$on.GetType().GetMethod('Load',$flags).Invoke($on,$a)|Out-Null
 Set-Field $on 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 if($health){Set-Field $health 'm_componentOnFire' $on}
}
function Setup-OnFire($case){
 Initialize-ReferenceExplosions
 $script:clock=New-Blank 'Game.SubsystemTime';$particles=New-ObjectOf 'Game.SubsystemParticles';$ambient=New-ObjectOf 'Game.SubsystemAmbientSounds'
 $script:entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'))
 Set-Field $entity 'm_components' ([Activator]::CreateInstance($entity.GetType().GetField('m_components',$flags).FieldType));Set-Field $entity 'm_isAddedToProject' ([bool](!$case.not_added))
 $project=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$list=[Activator]::CreateInstance($project.GetType().GetField('m_subsystems',$flags).FieldType)
 foreach($s in @($exSub,$clock,$particles,$ambient,$exAudio)){$list.Add($s);Set-Field $s 'm_project' $project}
 Set-Field $project 'm_subsystems' $list;Set-Field $entity 'm_project' $project
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');$cache.Invoke($null,@('Textures/FireParticle',[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))))|Out-Null
 Set-Field $exAudio 'm_subsystemTime' $clock
 $script:body=New-ObjectOf 'Game.ComponentBody';Set-Field $body 'm_entity' $entity;(Read-Field $entity 'm_components').Add($body)
 $body.Position=Vec3 .5 65 .5;Set-Property $body 'BoxSize' (Vec3 .5 1.77 .5);Set-Property $body 'StandingOnValue' ([Nullable[int]]1)
 $script:ownerA=New-Blank 'Game.ComponentCreature';$script:ownerB=New-Blank 'Game.ComponentCreature';$script:health=$null
 for($cx=-1;$cx-le1;$cx++){for($cz=-1;$cz-le1;$cz++){$null=$exTerrain.AllocateChunk($cx,$cz)}}
 foreach($b in $case.cells){$exTerrain.SetCellValueFast([int]$b[0],[int]$b[1],[int]$b[2],[int]$b[3])}
 if($case.fluid){Set-Property $body 'ImmersionFactor' ([single]$case.factor);Set-Property $body 'ImmersionFluidBlock' $blocks[[int]$case.fluid]}
 Load-OnFire ([single]$case.duration)
 if($case.health){
  $script:health=New-ObjectOf 'Game.ComponentHealth';$script:creature=New-Blank 'Game.ComponentCreature';$script:model=New-Blank 'Game.ComponentHumanModel';$sounds=New-Blank 'Game.ComponentCreatureSounds'
  Set-Property $creature 'ComponentBody' $body;Set-Property $creature 'ComponentCreatureModel' $model;Set-Property $creature 'ComponentCreatureSounds' $sounds
  Set-Field $health 'm_componentCreature' $creature;Set-Field $health 'm_componentOnFire' $on;Set-Field $health 'm_subsystemTime' $clock;Set-Field $health 'm_subsystemTerrain' $exSub;Set-Field $health 'm_subsystemGameInfo' (New-Blank 'Game.SubsystemGameInfo');Set-Field $health 'm_entity' $entity
  Set-Property $health 'Health' ([single]1);Set-Field $health 'm_lastHealth' ([single]1);Set-Property $health 'FireResilience' ([single]100);Set-Property $health 'FallResilience' ([single]8);Set-Property $health 'AirCapacity' ([single]100);Set-Property $health 'Air' ([single]1);Set-Field $health 'm_wasStanding' $true;Set-Property $health 'IsInvulnerable' ([bool]$case.invulnerable)
 }
}
if($onFireSetupOnly){return}
$cases=@(
 @{name='empty';ticks=100;cells=@();actions=@()},
 @{name='not_added';ticks=200;not_added=$true;cells=,@(0,65,0,104);actions=@()},
 @{name='touch_five_and_leave';ticks=660;health=$true;cells=,@(0,65,0,104);actions=,@{tick=160;kind='cell';point=@(0,65,0);value=0}},
 @{name='touch_intermittent';ticks=360;health=$true;cells=,@(0,65,0,104);actions=@(@{tick=75;kind='cell';point=@(0,65,0);value=0},@{tick=110;kind='cell';point=@(0,65,0);value=104})},
 @{name='invulnerable_still_burns';ticks=200;health=$true;invulnerable=$true;cells=,@(0,65,0,104);actions=@()},
 @{name='water_equal_half';ticks=90;duration=10;fluid=18;factor=.5;cells=@();actions=@()},
 @{name='water_over_half';ticks=90;duration=10;fluid=18;factor=.50001;cells=@();actions=@()},
 @{name='magma_equal_fifth';ticks=90;fluid=92;factor=.2;cells=@();actions=@()},
 @{name='magma_contact_damage';ticks=60;health=$true;fluid=92;factor=.1;cells=@();actions=@()},
 @{name='magma_over_fifth';ticks=120;fluid=92;factor=.20001;cells=@();actions=@()},
 @{name='burn_expire';ticks=90;duration=.05;cells=@();actions=@()},
 @{name='attacker_first_until_extinguish';ticks=120;cells=@();actions=@(@{tick=1;kind='set';duration=2;owner=1},@{tick=2;kind='set';duration=4;owner=2},@{tick=3;kind='set';duration=1;owner=2},@{tick=30;kind='extinguish'},@{tick=31;kind='set';duration=2;owner=2})},
 @{name='crouch_above_fire';ticks=180;cells=,@(0,67,0,104);actions=@(@{tick=2;kind='crouch';value=.8},@{tick=65;kind='crouch';value=0})},
 @{name='strict_next_check';ticks=8;cells=,@(0,65,0,104);actions=,@{tick=2;kind='equal_check'}},
 @{name='save_reload_duration_only';ticks=180;cells=,@(0,65,0,104);actions=@(@{tick=1;kind='set';duration=3;owner=1},@{tick=60;kind='reload'})}
)
$output=@();$timeType=$engine.GetType('Engine.Time')
foreach($case in $cases){
 Setup-OnFire $case;$elapsed=[double]0;$dt=[single](1./30.);$frames=@();$savedDuration=$null
 for($tick=1;$tick-le$case.ticks;$tick++){
  $elapsed += [double]$dt
  foreach($a in $case.actions|Where-Object{$_.tick-eq$tick}){
   switch($a.kind){
    'cell' {$exTerrain.SetCellValueFast([int]$a.point[0],[int]$a.point[1],[int]$a.point[2],[int]$a.value)}
    'set' {$owner=if($a.owner-eq1){$ownerA}elseif($a.owner-eq2){$ownerB}else{$null};$on.SetOnFire($owner,[single]$a.duration)}
    'extinguish' {$on.Extinguish()}
    'crouch' {Set-Field $body 'm_crouchFactor' ([single]$a.value)}
    'equal_check' {$elapsed=[double](Read-Field $on 'm_nextCheckTime')}
    'reload' {$values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$args=[object[]]::new(2);$args[0]=$values;$args[1]=$null;$on.GetType().GetMethod('Save',$flags).Invoke($on,$args)|Out-Null;$savedDuration=[single]$values['FireDuration'];$on.GetType().GetMethod('OnEntityRemoved',$flags).Invoke($on,@())|Out-Null;Load-OnFire $savedDuration}
   }
  }
  Set-Field $clock 'm_gameTime' $elapsed;Set-Field $clock 'm_gameTimeDelta' $dt
  $timeType.GetProperty('FrameStartTime',$sf).SetValue($null,$elapsed);$timeType.GetProperty('FrameDuration',$sf).SetValue($null,$dt)
  $on.Update($dt)
  if($health){Set-Field $model 'm_eyePosition' ($body.Position+(Vec3 0 1.5 0));$health.Update($dt)}
  $part=Read-Field $on 'm_onFireParticleSystem';$attacker=if([Object]::ReferenceEquals($on.Attacker,$ownerA)){1}elseif([Object]::ReferenceEquals($on.Attacker,$ownerB)){2}else{0}
  $frames+=,[ordered]@{tick=$tick;time=$elapsed;duration=(Read-Field $on 'm_fireDuration');touches=$on.TouchesFire;count=(Read-Field $on 'm_fireTouchCount');next=(Read-Field $on 'm_nextCheckTime');random=(Read-Field $on 'm_random').State;attacker=$attacker;particles=($null-ne$part);particle_position=$(if($part){V $part.Position}else{@(0,0,0)});radius=$(if($part){$part.Radius}else{0});sound_volume=(Read-Field $on 'm_soundVolume');sounds=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;pitch=$_.Pitch;volume=$_.Volume;time=$_.Time}});health=$(if($health){$health.Health}else{$null});saved_duration=$savedDuration}
 }
 $actions=@();foreach($a in $case.actions){$out=[ordered]@{tick=$a.tick;kind=$a.kind};foreach($k in @('point','value','duration','owner')){if($a.ContainsKey($k)){$out[$k]=$a[$k]}};$actions+=,$out}
 $output+=,[ordered]@{name=$case.name;ticks=$case.ticks;dt=$dt;added=(!$case.not_added);initial_duration=[single]$case.duration;fluid=[int]$case.fluid;factor=[single]$case.factor;cells=$case.cells;actions=$actions;health=[bool]$case.health;invulnerable=[bool]$case.invulnerable;frames=$frames}
 Write-Host "Exported original OnFire $($case.name)"
}
Setup-OnFire @{cells=@()};$check=$on.GetType().GetMethod('CheckIfBodyTouchesFire',$flags);$contacts=@()
foreach($value in @((0..15|ForEach-Object{104-bor($_-shl14)}),209,(209-bor(1-shl14)),(209-bor(16-shl14)))|ForEach-Object{$_}){
 $exTerrain.SetCellValueFast(0,65,0,[int]$value)
 foreach($x in @(-.50001,-.5,-.00001,0,.5,1,1.5,1.50001)){foreach($z in @(-.50001,-.5,0,.5,1,1.5,1.50001)){foreach($y in @(62.98,63,65,66,66.25)){
  $body.Position=Vec3 $x $y $z;$bounds=$body.BoundingBox
  $contacts+=,[ordered]@{value=$value;min=(V $bounds.Min);max=(V $bounds.Max);touches=$check.Invoke($on,@())}
 }}}
}
$hashes['BlocksData.txt']=(Get-FileHash (Join-Path $root 'assets/imported/BlocksData.txt')).Hash.ToLowerInvariant()
$data=[ordered]@{format='ONFIRE24/1';assemblies=$hashes;scope='Unmodified ComponentOnFire.Load/Update/Save/CheckIfBodyTouchesFire and optional ComponentHealth.Update. Fixed body, real time matched to game time; health total elapsed delta 0 disables unrelated regeneration, no player/armor/death paths.';cases=$output;contacts=$contacts}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $data -Depth 30 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='ONFIRE24/1';assemblies=$hashes;cases=$cases.Count;contacts=$contacts.Count;frames=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
