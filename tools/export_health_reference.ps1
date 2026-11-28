[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/health24'),[switch]$SetupOnly)
$healthSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_metabolism_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Health-Parameters($entity,[string]$component){
 $r=[ordered]@{};if($entity.InheritanceParent){$r=Health-Parameters $byGuid[$entity.InheritanceParent] $component}
 $n=$entity.SelectSingleNode("MemberComponentTemplate[@Name='$component']");if($n){$v=Parameters $n;foreach($k in $v.Keys){$r[$k]=$v[$k]}};return $r
}
function Setup-Health($case){
 Setup-Metabolism
 $script:hp=Health-Parameters ($db.SelectSingleNode("//EntityTemplate[@Name='$($case.template)']")) 'Health'
 $script:h=$vitalHealth;$script:hc=Read-Field $h 'm_componentCreature'
 foreach($pair in @(@('m_subsystemTime',$clothingClock),@('m_subsystemTerrain',$exSub),@('m_subsystemGameInfo',$clothingInfo),@('m_subsystemParticles',$clothingParticles),@('m_subsystemPickables',$clothingPicks))){Set-Field $h $pair[0] $pair[1]}
 Set-Field $h 'm_componentPlayer' $(if($case.player){$clothingPlayer}else{$null})
 Set-Property $hc 'ComponentCreatureSounds' $vitalSounds;Set-Property $hc 'ComponentCreatureModel' $metaModel
 Set-Field $vitalSounds 'm_painSound' ''
 $script:healthSpawn=New-ObjectOf 'Game.ComponentSpawn';Set-Field $healthSpawn 'm_subsystemGameInfo' $clothingInfo;Set-Property $hc 'ComponentSpawn' $healthSpawn
 $script:healthFire=New-ObjectOf 'Game.ComponentOnFire';Set-Field $h 'm_componentOnFire' $healthFire
 $script:healthBar=New-ObjectOf 'Game.ValueBarWidget';Set-Property $clothingGui 'HealthBarWidget' $healthBar
 $entity=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));$f=$entity.GetType().GetField('m_components',$flags);$f.SetValue($entity,[Activator]::CreateInstance($f.FieldType));Set-Field $h 'm_entity' $entity
 $texture=Read-Field $clothing 'm_skinTexture';$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Textures/KillParticle',$texture))|Out-Null
 foreach($name in @('AirCapacity','AttackResilience','FallResilience','FireResilience','CorpseDuration')){Set-Property $h $name ([single]$hp[$name])}
 Set-Property $h 'BreathingMode' ([Enum]::Parse($game.GetType('Game.BreathingMode'),$hp.BreathingMode));Set-Property $h 'CanStrand' ([bool]::Parse($hp.CanStrand))
 Set-Property $h 'Health' ([single]$case.health);Set-Property $h 'Air' ([single]1);Set-Property $h 'IsInvulnerable' ([bool]$case.invulnerable)
}
if($healthSetupOnly){return}
$cases=@(
 @{name='regen-fed';template='Player';player=$true;health=.4;food=.9;ticks=600},
 @{name='regen-half';template='Player';player=$true;health=.4;food=.5;ticks=120},
 @{name='regen-sleep';template='Player';player=$true;health=.4;food=.1;sleep=1;ticks=600},
 @{name='regen-harmless';template='Player';player=$true;health=.4;food=0;mode=1;ticks=600},
 @{name='regen-starving-asleep';template='Player';player=$true;health=.4;food=0;sleep=1;ticks=120},
 @{name='regen-time-acceleration';template='Player';player=$true;health=.9;food=.9;delta=100;ticks=120},
 @{name='suffocate';template='Player';player=$true;health=1;fluid=$true;ticks=950},
 @{name='suffocate-resilient';template='Player';player=$true;health=1;fluid=$true;resilience=2.5;ticks=950},
 @{name='air-recovery';template='Player';player=$true;health=1;fluid=$true;recover=$true;ticks=600},
 @{name='altitude';template='Player';player=$true;health=1;y=260;ticks=800},
 @{name='magma';template='Player';player=$true;health=1;magma=$true;immersion=.2;ticks=180},
 @{name='creative-magma';template='Player';player=$true;health=1;magma=$true;immersion=.6;invulnerable=$true;ticks=120},
 @{name='crushed';template='Player';player=$true;health=1;crushed=.3;invulnerable=$true;ticks=180},
 @{name='crushed-boundary';template='Player';player=$true;health=1;crushed=.2;ticks=120},
 @{name='fall';template='Player';player=$true;health=1;fall=11.5;ticks=120},
 @{name='fall-resilient';template='Player';player=$true;health=1;fall=11.5;resilience=2.5;ticks=120},
 @{name='fall-standing';template='Player';player=$true;health=1;fall=11.5;standing=$true;ticks=120},
 @{name='world-floor';template='Player';player=$true;health=1;y=-1;invulnerable=$true;ticks=680},
 @{name='world-ceiling';template='Player';player=$true;health=1;y=297;invulnerable=$true;ticks=680},
 @{name='fire';template='Player';player=$true;health=1;fire=$true;ticks=600},
 @{name='cow-regen';template='Cow';health=.4;ticks=600},
 @{name='fish-stranding';template='Bass_Freshwater';health=1;ticks=720},
 @{name='fish-water';template='Bass_Freshwater';health=1;immersion=.25000003;ticks=120},
 @{name='fish-edge';template='Bass_Freshwater';health=1;immersion=.25;ticks=120},
 @{name='fish-standing-zero';template='Bass_Freshwater';health=1;standing_zero=$true;ticks=120},
 @{name='fish-ice';template='Bass_Freshwater';health=1;embedded=$true;ticks=120},
 @{name='corpse';template='Cow';health=1;fall=30;ticks=900;dt=1},
 @{name='invulnerability-injury';template='Player';player=$true;health=.5;invulnerable=$true;injury=$true;ticks=90}
)
$traces=[Collections.Generic.List[object]]::new()
foreach($case in $cases){
 Setup-Health $case
 $frames=[Collections.Generic.List[object]]::new();$dt=[single]$(if($case.dt){$case.dt}else{1./30.});$delta=[single]$(if($case.delta){$case.delta}else{$dt})
 $food=[single]$(if($case.ContainsKey('food')){$case.food}else{0});$mode=[int]$(if($case.mode){$case.mode}else{2});$resilience=[single]$(if($case.resilience){$case.resilience}else{1.25})
 $clothingInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode);Set-Property $vitals 'Food' $food;Set-Property $metaLevel 'ResilienceFactor' $resilience
 for($tick=1;$tick-le$case.ticks;$tick++){
  $time=[double]$tick*[double]$dt;$age=$time;$y=[single]$(if($case.ContainsKey('y')){$case.y}else{65});$fluid=[bool]$case.fluid-and!($case.recover-and$tick-gt300);$collision=[single]$(if($tick-eq2){$case.fall}else{0})
  Set-Field $clothingClock 'm_gameTime' $time;Set-Field $clothingClock 'm_gameTimeDelta' $dt;Set-Property $clothingInfo 'TotalElapsedGameTime' $age;Set-Property $clothingInfo 'TotalElapsedGameTimeDelta' $delta
  $clothingBody.Position=Vec3 .5 $y .5;Set-Field $metaModel 'm_eyePosition' (Vec3 .5 66.5 .5);$exTerrain.SetCellValueFast(0,66,0,$(if($fluid){18}else{0}))
  Set-Field $metaSleep 'm_sleepFactor' ([single]$case.sleep)
  Set-Property $clothingBody 'ImmersionFactor' ([single]$case.immersion);Set-Property $clothingBody 'ImmersionFluidBlock' $(if($case.magma){$blocks[92]}else{$null})
  Set-Field $clothingBody 'm_embeddedInIceCounter' ([int]$(if($case.embedded){2}else{0}));Set-Property $clothingBody 'CrushedTime' ([single]$case.crushed)
  Set-Property $clothingBody 'CollisionVelocityChange' (Vec3 0 $collision 0)
  $standing=$(if($case.standing_zero){[Nullable[int]]0}elseif($case.standing){[Nullable[int]]3}else{$null});Set-Property $clothingBody 'StandingOnValue' $standing
  Set-Field $healthFire 'm_fireDuration' ([single][int][bool]$case.fire)
  if($case.injury){$h.Injure([single]0.1,$null,($tick-eq2),'test injury')}
  Set-Property $vitalOverlays 'RedoutFactor' ([single]0);(Read-Field $clothingMessages 'm_messages').Clear();$clothingMessages.Children.Clear();Set-Field $healthBar 'm_flashCount' ([single]0)
  try{$h.Update($dt)}catch{Write-Host "FAILED health $($case.name) tick $tick";throw}
  $context=[ordered]@{time=$time;age=$age;dt=$dt;age_delta=$delta;player=[bool]$case.player;mode=$mode;food=$food;sleep=[single]$case.sleep;resilience=$resilience;invulnerable=[bool]$case.invulnerable;y=$y;eye_fluid=$fluid;immersion=[single]$case.immersion;magma=[bool]$case.magma;embedded=[bool]$case.embedded;crushed=[single]$case.crushed;collision=$collision;standing=$standing;standing_body=$false;burning=[bool]$case.fire}
  $state=[ordered]@{health=$h.Health;air=$h.Air;change=$h.HealthChange;last=(Read-Field $h 'm_lastHealth');was_standing=(Read-Field $h 'm_wasStanding');red=(Read-Field $h 'm_redScreenFactor');cause=$h.CauseOfDeath;death_time=$h.DeathTime;particles=(Read-Field $clothingParticles 'm_particleSystems').Count;flash=(Read-Field $healthBar 'm_flashCount');bar=$healthBar.Value;overlay=$vitalOverlays.RedoutFactor;despawn=$healthSpawn.IsDespawning;messages=@((Read-Field $clothingMessages 'm_messages')|ForEach-Object{$_.LabelWidget.Text})}
  $frames.Add([ordered]@{context=$context;injury=[bool]$case.injury;ignore=($tick-eq2);state=$state})
 }
 $traces.Add([ordered]@{name=$case.name;template=$case.template;profile=$hp;initial=[single]$case.health;frames=$frames});Write-Host "Executed original Health.Update $($case.name): $($frames.Count) frames"
}
$doc=[ordered]@{format='HEALTH24/1';assemblies=$hashes;scope='Actual unmodified ComponentHealth.Update/Heal/Injure, original KillParticleSystem constructor and empty Entity.FindComponents<IInventory>, original health bar/overlays/messages/ComponentSpawn.Despawn. Explicit prior-body contexts; player stats null, attacker null, pain folder empty; no body/controller/spawn/wait input execution claimed.';traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 6))
