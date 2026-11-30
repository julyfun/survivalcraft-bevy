[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/escape-reference'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_shapes.ps1');Initialize-ReferenceShapes
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_behavior.ps1')
. (Join-Path $PSScriptRoot 'reference_combat.ps1')
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location,$entities.Location) -TypeDefinition ([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'reference_roaming.cs')))
$profiles=[ordered]@{}
foreach($v in $game.GetType('Game.DatabaseManager').GetProperty('EntitiesValuesDictionaries').GetValue($null)){
 if($v.ContainsKey('Locomotion')){
  Setup-Navigation $v.DatabaseObject.Name 42
  $project=Read-Field $exSub 'm_project';$stats=New-ObjectOf 'Game.SubsystemPlayerStats';(Read-Field $project 'm_subsystems').Add($stats);Set-Field $stats 'm_project' $project
  $spawn=New-ObjectOf 'Game.ComponentSpawn';Set-Field $spawn 'm_entity' $entity;(Read-Field $entity 'm_components').Add($spawn)
  $key=if($v.ContainsKey('Creature')){'Creature'}else{'Player'};$categoryValid=$true;try{Nav-Load $footCreature $v[$key]}catch{if($_.Exception.GetBaseException().Message-ne'A single category must be assigned for creature.'){throw};$categoryValid=$false;Write-Host "Original rejects abstract category: $($v.DatabaseObject.Name)"}
  $profiles[$v.DatabaseObject.Name]=[ordered]@{fly=$v.ContainsKey('FlyAwayBehavior');swim=$v.ContainsKey('SwimAwayBehavior');category=[int]$footCreature.Category;category_valid=$categoryValid}
 }
}
function Setup-Escape([string]$kind,[string]$scene,[int]$seed){
 Setup-Behavior $(if($kind-eq'fly'){'Seagull'}else{'Bass_Freshwater'}) $seed
 $script:escape=New-ObjectOf $(if($kind-eq'fly'){'Game.ComponentFlyAwayBehavior'}else{'Game.ComponentSwimAwayBehavior'})
 $script:escapeTerrain=[RoamProbe]::World($scene);Set-Property $exSub 'Terrain' $escapeTerrain;$script:exTerrain=$escapeTerrain
 Set-Field $escape 'm_entity' $entity;Set-Field $escape 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed)))
 (Read-Field $entity 'm_components').Add($escape);Nav-Load $escape ([Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary')))
 $body.Position=Vec3 0.5 65 0.5
 Set-Property $footCreature 'Category' ([Enum]::ToObject($game.GetType('Game.CreatureCategory'),16))
 $script:threat=New-ObjectOf 'Game.ComponentBody';$script:threatCreature=New-Blank 'Game.ComponentCreature'
 Set-Property $threatCreature 'Category' ([Enum]::ToObject($game.GetType('Game.CreatureCategory'),2));Set-Property $threatCreature 'ComponentBody' $threat
 $project=Read-Field $exSub 'm_project';$script:threatEntity=Combat-Entity $project @($threat,$threatCreature);$threat.Position=Vec3 0.5 65 2.5
 $navBodies.GetType().GetMethod('AddBody',$flags).Invoke($navBodies,@($threat))|Out-Null
}
function Escape-State {
 return [ordered]@{state=(Read-Field $escape 'm_stateMachine').CurrentState;active=$game.GetType('Game.ComponentBehavior').GetProperty('IsActive').GetValue($escape);importance=$escape.ImportanceLevel;random=(Read-Field $escape 'm_random').State;next=$(if($escape.GetType().Name-eq'ComponentFlyAwayBehavior'){Read-Field $escape 'm_nextUpdateTime'}else{0});attacker=$(if($escape.GetType().Name-eq'ComponentSwimAwayBehavior'){$null-ne(Read-Field $escape 'm_attacker')}else{$false});forget=$(if($escape.GetType().Name-eq'ComponentSwimAwayBehavior'){Read-Field $escape 'm_timeToForgetAttacker'}else{0});destination=$(if($null-ne$behaviorPath.Destination){V $behaviorPath.Destination}else{$null});speed=$behaviorPath.Speed;range=$behaviorPath.Range;ignore=$behaviorPath.IgnoreHeightDifference;ray=$behaviorPath.RaycastDestination;sound_random=(Read-Field $footSounds 'm_random').State;last_sound=(Read-Field $footSounds 'm_lastSoundTime');clip_random=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)}
}
$scores=@()
Setup-Escape 'fly' 'fly-flat' 42
foreach($category in @(1,2,4,8,16,3)){
 Set-Property $threatCreature 'Category' ([Enum]::ToObject($game.GetType('Game.CreatureCategory'),$category))
 foreach($q in @(@(0.5,65,0.5),@(0.5,68.9999,0.5),@(0.5,69,0.5),@(8.5,65,0.5),@(25.5,70,0.5))){foreach($look in @($null,@(0,0,-1),@(0,0,1))){
  $args=[object[]]@($body.Position,(Vec3 $q[0] $q[1] $q[2]),$(if($null-ne$look){Vec3 $look[0] $look[1] $look[2]}else{$null}))
  $value=$escape.GetType().GetMethod('ScoreSafePlace',$flags).Invoke($escape,$args)
  $scores+=,[ordered]@{kind='fly';current=(V $body.Position);safe=$q;look=$look;threat=(V $threat.Position);category=$category;value=$value}
 }}
};$escapeTerrain.Dispose()
Setup-Escape 'swim' 'pool' 42
foreach($attacker in @($false,$true)){Set-Field $escape 'm_attacker' $(if($attacker){$threat}else{$null});foreach($q in @(@(.5,65,.5),@(8.5,65,.5),@(-12.5,70,12.5))){foreach($herd in @($null,@(.5,65,.5),@(18.5,65,18.5))){
 $args=[object[]]@($body.Position,(Vec3 $q[0] $q[1] $q[2]),$(if($null-ne$herd){Vec3 $herd[0] $herd[1] $herd[2]}else{$null}))
 $value=$escape.GetType().GetMethod('ScoreSafePlace',$flags).Invoke($escape,$args)
 $scores+=,[ordered]@{kind='swim';current=(V $body.Position);safe=$q;herd=$herd;attacker=$(if($attacker){V $threat.Position}else{$null});value=$value}
}}};$escapeTerrain.Dispose()
$destinations=@()
foreach($kind in @('fly','swim')){$scenes=if($kind-eq'fly'){@('fly-flat','fly-heights','fly-ridge','empty')}else{@('pool','shallow','empty','magma-wall','slab-wall')};foreach($scene in $scenes){foreach($seed in @(0,1,42,9217)){
 Setup-Escape $kind $scene $seed
 if($kind-eq'swim'){$escape.SwimAwayFrom($threat)}
 $before=(Read-Field $escape 'm_random').State;$value=$escape.GetType().GetMethod('FindSafePlace',$flags).Invoke($escape,@())
 $destinations+=,[ordered]@{kind=$kind;scene=$scene;seed=$seed;position=(V $body.Position);size=(V $body.BoxSize);attacker=(V $threat.Position);category=2;before=$before;after=(Read-Field $escape 'm_random').State;value=(V $value)};$escapeTerrain.Dispose()
}}}
$traces=@();foreach($kind in @('fly','swim')){foreach($case in @('scan','damage','low-health','noise','collision','attacker','far-forget','stuck','arrival','deactivate','reattack','unsafe-goal')){
 $scene=if($kind-eq'fly'){'fly-flat'}else{'pool'};Setup-Escape $kind $scene 42
 if($case-eq'scan'){$threat.Position=Vec3 .5 65 -2.5}elseif($case-eq'unsafe-goal'){$threat.Position=Vec3 .5 65 2.5}else{$threat.Position=Vec3 30.5 65 30.5};$navBodies.Update([single]0)
 $frames=@();$time=[double]0;$dt=[single](1./30.)
 for($tick=1;$tick-le750;$tick++){
  $time+=[double]$dt;Behavior-FrameClock $time $dt $tick
  $active=$tick-ge3-and$tick-lt180-and$case-ne'far-forget';if($case-eq'deactivate'-and$tick-ge20){$active=$false};if($game.GetType('Game.ComponentBehavior').GetProperty('IsActive').GetValue($escape)-ne$active){$escape.IsActive=$active}
  $health=[single]$(if($case-eq'low-health'){.32}else{1});$change=[single]$(if((($case-in@('damage','low-health')-or($kind-eq'fly'-and$case-in@('stuck','arrival','deactivate','unsafe-goal')))-and$tick-eq2)-or($case-eq'reattack'-and$tick-in@(2,5))){-.1}else{0});Set-Property $footHealth 'Health' $health;Set-Property $footHealth 'HealthChange' $change
  $attacked=$kind-eq'swim'-and$tick-eq2-and$case-in@('attacker','far-forget','stuck','arrival','deactivate','reattack')
  if($attacked){$escape.SwimAwayFrom($threat);if($case-ne'far-forget'){$threat.Position=Vec3 .5 65 2.5}}
  $loudness=$null;$collision=$false
  if($kind-eq'fly'-and$case-eq'noise'-and$tick-in@(1,2,5)){$loudness=[single]$(if($tick-eq1){.24999}else{.25});$escape.HearNoise($threat,$threat.Position,$loudness)}
  if($kind-eq'fly'-and$case-eq'collision'-and$tick-in@(2,5)){$collision=$true;$body.GetType().GetField('CollidedWithBody',$flags).GetValue($body).DynamicInvoke(@($threat))|Out-Null}
  if($tick-eq25-and$case-eq'unsafe-goal'){Set-Property $behaviorPath 'Destination' $body.Position}
  if($tick-eq25-and$case-eq'stuck'){Set-Property $behaviorPath 'IsStuck' $true}
  if($tick-eq25-and$case-eq'arrival'){$behaviorPath.SetDestination($null,[single]0,[single]0,0,$false,$false,$false,$null)}
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear()
  $escape.Update($dt)
  $frames+=,[ordered]@{tick=$tick;time=$time;active=$active;health=$health;change=$change;attacked=$attacked;attacker_position=(V $threat.Position);loudness=$loudness;collision=$collision;forced_unsafe=($tick-eq25-and$case-eq'unsafe-goal');forced_stuck=($tick-eq25-and$case-eq'stuck');forced_arrival=($tick-eq25-and$case-eq'arrival');state=(Escape-State)}
 }
 $traces+=,[ordered]@{kind=$kind;scene=$scene;case=$case;seed=42;dt=$dt;position=(V $body.Position);size=(V $body.BoxSize);threat=$(if($case-eq'scan'){@(.5,65,-2.5)}elseif($case-eq'unsafe-goal'){@(.5,65,2.5)}else{@(30.5,65,30.5)});category=2;frames=$frames};$escapeTerrain.Dispose();Write-Host "Executed $kind $case"
}}
$doc=[ordered]@{format='ESCAPE24/1';assemblies=$hashes;scope='Unmodified original FlyAway/SwimAway Load, scoring, FindSafePlace, real noise/collision callback and Update. Actual Creature.Load category assignment for all 77 locomotion templates, explicitly recording original zero-category abstract-template rejection; explicit predator spatial registration, terrain and active/path/health inputs; no live gameplay injection proof. Herd score nullable argument declared; integration tested separately.';profiles=$profiles;wings=@($listContent.Invoke($null,@('Audio/Creatures/Wings'))|ForEach-Object{$_.Name});scores=$scores;destinations=$destinations;traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 32 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();profiles=$profiles.Count;scores=$scores.Count;destinations=$destinations.Count;traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
