[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/lightning24'),[switch]$SetupOnly)
$lightningSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_on_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Sky-Store([string]$name,$value){
 $type=$script:lightSky.GetType();while($type){$field=$type.GetField($name,$flags);if($field){break};$type=$type.BaseType};if(!$field){throw "Missing sky $name"}
 $method=[Reflection.Emit.DynamicMethod]::new('SetLightningDependency',[void],[type[]]@([object],[object]),[object].Module,$true);$il=$method.GetILGenerator();$il.Emit([Reflection.Emit.OpCodes]::Ldarg_0);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$field.DeclaringType);$il.Emit([Reflection.Emit.OpCodes]::Ldarg_1);if($field.FieldType.IsValueType){$il.Emit([Reflection.Emit.OpCodes]::Unbox_Any,$field.FieldType)}else{$il.Emit([Reflection.Emit.OpCodes]::Castclass,$field.FieldType)};$il.Emit([Reflection.Emit.OpCodes]::Stfld,$field);$il.Emit([Reflection.Emit.OpCodes]::Ret);$method.CreateDelegate([Action[object,object]]).Invoke($lightSky,$value)
}
function Sky-Read([string]$name){
 $field=$script:lightSky.GetType().GetField($name,$flags);$method=[Reflection.Emit.DynamicMethod]::new('ReadLightningDependency',[object],[type[]]@([object]),[object].Module,$true);$il=$method.GetILGenerator();$il.Emit([Reflection.Emit.OpCodes]::Ldarg_0);$il.Emit([Reflection.Emit.OpCodes]::Castclass,$field.DeclaringType);$il.Emit([Reflection.Emit.OpCodes]::Ldfld,$field);if($field.FieldType.IsValueType){$il.Emit([Reflection.Emit.OpCodes]::Box,$field.FieldType)};$il.Emit([Reflection.Emit.OpCodes]::Ret);return $method.CreateDelegate([Func[object,object]]).Invoke($lightSky)
}
function Setup-Lightning($case){
 Setup-OnFire @{duration=0;cells=@();health=$false}
 $script:lightSky=New-Blank 'Game.SubsystemSky';$script:lightBodies=Read-Field $ex 'm_subsystemBodies';$script:lightParticles=New-ObjectOf 'Game.SubsystemParticles';$script:lightStats=New-ObjectOf 'Game.SubsystemPlayerStats'
 $script:lightInfo=New-ObjectOf 'Game.SubsystemGameInfo';$script:lightSettings=New-ObjectOf 'Game.WorldSettings';Set-Property $lightInfo 'WorldSettings' $lightSettings
 $lightSettings.EnvironmentBehaviorMode=[Enum]::Parse($game.GetType('Game.EnvironmentBehaviorMode'),$(if($case.static){'Static'}else{'Living'}))
 $script:lightProject=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Project'));$subs=[Activator]::CreateInstance($lightProject.GetType().GetField('m_subsystems',$flags).FieldType)
 $textures=New-ObjectOf 'Game.SubsystemBlocksTexture';Set-Property $textures 'BlocksTexture' ([Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D')))
 foreach($sub in @($exSub,$clock,$exAudio,$ex,$lightParticles,$textures,$lightStats,$lightInfo,$lightBodies)){$subs.Add($sub);Set-Field $sub 'm_project' $lightProject};Set-Field $lightProject 'm_subsystems' $subs
 foreach($pair in @(@('m_subsystemTime',$clock),@('m_subsystemTerrain',$exSub),@('m_subsystemAudio',$exAudio),@('m_subsystemGameInfo',$lightInfo),@('m_subsystemBodies',$lightBodies),@('m_subsystemParticles',$lightParticles))){Sky-Store $pair[0] $pair[1]};Set-Field $lightSky 'm_project' $lightProject
 $script:lightRandom=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$case.seed));Sky-Store 'm_random' $lightRandom
 Sky-Store 'm_lastLightningStrikeTime' ([double]$case.last);Set-Field $clock 'm_gameTime' ([double]$case.time)
 if($case.active){Sky-Store 'm_lightningStrikePosition' (Vec3 5 70 8);Sky-Store 'm_lightningStrikeBrightness' ([single]0.3)}
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set');foreach($name in @('Audio/ThunderNear/Probe','Audio/ThunderFar/Probe')){$cache.Invoke($null,@($name,[object]::new()))|Out-Null}
 $listeners=Read-Field $exAudio 'm_listenerPositions';$listeners.Clear();foreach($p in $case.listeners){$listeners.Add((Vec3 $p[0] $p[1] $p[2]))}
 $game.GetType('Game.LightingManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
 foreach($p in (,@(0,65,0,3))+$case.cells){$exTerrain.SetCellValueFast([int]$p[0],[int]$p[1],[int]$p[2],[int]$p[3])}
 $script:lightActors=@();$index=0
 foreach($spec in $case.bodies){
  $e=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($entities.GetType('GameEntitySystem.Entity'));Set-Field $e 'm_components' ([Activator]::CreateInstance($e.GetType().GetField('m_components',$flags).FieldType));Set-Field $e 'm_project' $lightProject
  $b=New-ObjectOf 'Game.ComponentBody';Set-Field $b 'm_entity' $e;(Read-Field $e 'm_components').Add($b);$b.Position=Vec3 $spec.position[0] $spec.position[1] $spec.position[2]
  $on=$null;if($spec.fire){$on=New-Blank 'Game.ComponentOnFire';Set-Field $on 'm_entity' $e;(Read-Field $e 'm_components').Add($on)}
  $stats=$null;if($spec.player){$player=New-Blank 'Game.ComponentPlayer';Set-Field $player 'm_entity' $e;Set-Field $player 'm_subsystemPlayerStats' $lightStats;$pd=New-Blank 'Game.PlayerData';Set-Property $pd 'PlayerIndex' $index;Set-Property $player 'PlayerData' $pd;(Read-Field $e 'm_components').Add($player);$stats=$lightStats.GetPlayerStats($index)}
  $lightBodies.GetType().GetMethod('AddBody',$flags).Invoke($lightBodies,@($b))|Out-Null
  $script:lightActors+=,[ordered]@{body=$b;fire=$on;stats=$stats;spec=$spec};$index++
 }
}
if($lightningSetupOnly){return}
$baseBodies=@();foreach($p in @(@(.5,65,.5),@(4.4999,65,.5),@(4.5,65,.5),@(7.9,65,.5),@(8.01,65,.5),@(.5,63.5,.5),@(.5,63.50001,.5),@(.5,63.4999,.5),@(-7.9,65,.5),@(.5,70,.5))){$baseBodies+=,@{position=$p;fire=$true;player=$true}};$baseBodies+=,@{position=@(1.,65.,1.);fire=$false;player=$true}
$cases=@();foreach($seed in @(0,1,2,42,-9217)){foreach($distance in @(0,39.999,40,199.999,200)){$cases+=,@{name="seed-$seed-listener-$distance";seed=$seed;time=2;last=0;listeners=,@([single](.5+$distance),400,.5);bodies=$baseBodies;cells=@()}}}
foreach($time in @(0,0.99999,1,1.00001)){$cases+=,@{name="strict-time-$time";seed=42;time=$time;last=0;listeners=,@(.5,66,.5);bodies=$baseBodies;cells=@()}}
$cases+=,@{name='active-strike-refused';seed=42;time=50;last=0;active=$true;listeners=,@(.5,66,.5);bodies=$baseBodies;cells=@()}
$cases+=,@{name='static-world';seed=42;time=2;last=0;static=$true;listeners=,@(.5,66,.5);bodies=$baseBodies;cells=@()}
foreach($leaf in @(12,13,14,225,263)){foreach($manual in @($false,$true)){$cases+=,@{name="leaf-$leaf-manual-$manual";seed=42;time=2;last=0;manual=$manual;listeners=,@(.5,66,.5);bodies=$baseBodies;cells=,@(1,66,1,$leaf)}}}
$cases+=,@{name='leaf-outside-neighborhood';seed=42;time=2;last=0;listeners=,@(.5,66,.5);bodies=$baseBodies;cells=,@(2,65,0,12)}
$cases+=,@{name='two-listeners-horizontal';seed=42;time=2;last=0;listeners=@(@(150,66,100),@(.5,500,.5));bodies=$baseBodies;cells=@()}
$cases+=,@{name='negative-area-burn-order';seed=42;time=2;last=0;listeners=,@(.5,66,.5);bodies=($baseBodies+@(@{position=@(-.5,65,.5);fire=$true;player=$true}));cells=@()}
$output=@()
foreach($case in $cases){
 Setup-Lightning $case
 $before=$lightRandom.State;$target=Vec3 .5 65 .5
 $candidates=[Activator]::CreateInstance($engine.GetType('Engine.DynamicArray`1').MakeGenericType($game.GetType('Game.ComponentBody')));$lightBodies.FindBodiesAroundPoint((Vec2 .5 .5),[single]4,$candidates);$order=@();foreach($candidate in $candidates){for($i=0;$i-lt$lightActors.Count;$i++){if([object]::ReferenceEquals($candidate,$lightActors[$i].body)){$order+=,$i}}}
 $lightSky.MakeLightningStrike($target,[bool]$case.manual)
 $bodyOutput=@();foreach($a in $lightActors){$bodyOutput+=,[ordered]@{input=[ordered]@{position=$a.spec.position;fire=[bool]$a.spec.fire;player=[bool]$a.spec.player};duration=$(if($a.fire){Read-Field $a.fire 'm_fireDuration'}else{$null});strikes=$(if($a.stats){$a.stats.StruckByLightning}else{$null})}}
 $systems=@();foreach($system in (Read-Field $lightParticles 'm_particleSystems').Keys){$systems+=,[ordered]@{type=$system.GetType().FullName;particles=(Read-Field $system 'm_particles').Length}}
 $position=Sky-Read 'm_lightningStrikePosition'
 $output+=,[ordered]@{name=$case.name;seed=$case.seed;time=[double]$case.time;last=[double]$case.last;active=[bool]$case.active;living=![bool]$case.static;manual=[bool]$case.manual;target=@(.5,65,.5);listeners=$case.listeners;cells=$case.cells;bodies=$bodyOutput;candidate_order=$order;random_before=$before;random_after=$lightRandom.State;accepted=((Sky-Read 'm_lastLightningStrikeTime')-eq[double]$case.time-and(!$case.active)-and$case.time-gt$case.last);last_after=(Sky-Read 'm_lastLightningStrikeTime');position=$(if($position){V $position}else{$null});brightness=(Sky-Read 'm_lightningStrikeBrightness');sounds=@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;volume=$_.Volume;pitch=$_.Pitch;time=$_.Time}});explosions=(Get-ExplosionRequests);systems=$systems}
}

# Original UpdateLightning, including replacement sampling, invalid chunks,
# zero intensity RNG consumption, strict periodic event, and busy-sky early break.
$selections=@()
foreach($case in @(
 @{name='ready-seed-0';seed=0;count=4000;rain=1;intensity=1},
 @{name='ready-seed-42';seed=42;count=4000;rain=1;intensity=1},
 @{name='invalid-alternating';seed=2;count=3000;rain=1;intensity=1;invalid=$true},
 @{name='busy-sky';seed=42;count=4000;rain=1;intensity=1;busy=$true},
 @{name='autumn-first-storm';seed=42;count=4000;rain=1;intensity=2},
 @{name='zero-intensity';seed=42;count=12;rain=1;intensity=0},
 @{name='not-full-rain';seed=42;count=12;rain=.99999;intensity=1},
 @{name='between-seconds';seed=42;count=12;rain=1;intensity=1;offset=.5}
)){
 Setup-Lightning @{seed=1;time=2;last=0;static=$true;listeners=@();bodies=@();cells=@()}
 $weather=New-Blank 'Game.SubsystemWeather';Set-Property $weather 'SubsystemTime' $clock;Set-Property $weather 'SubsystemTerrain' $exSub;Set-Property $weather 'SubsystemSky' $lightSky
 $random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$case.seed));Set-Field $weather 'm_random' $random;Set-Field $weather 'm_lightningIntensity' ([single]$case.intensity);Set-Property $weather 'PrecipitationIntensity' ([single]$case.rain)
 $chunks=@();$index=0
 foreach($chunk in $exTerrain.AllocatedChunks){$ready=!$case.invalid-or$index%2-eq0;$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),$(if($ready){'Valid'}else{'InvalidContents1'}));$chunks+=,[ordered]@{key=@($chunk.Coords.X,$chunk.Coords.Y);ready=$ready};$index++;foreach($x in 0..15){foreach($z in 0..15){$exTerrain.SetTopHeight($chunk.Origin.X+$x,$chunk.Origin.Y+$z,64)}}}
 $exTerrain.SetTopHeight(4,5,90)
 $trace=@();for($i=0;$i-lt$case.count;$i++){
  $time=[double]($i+2)+[double]$case.offset;Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' ([single](1./30));Sky-Store 'm_lastLightningStrikeTime' ([double]0);Sky-Store 'm_lightningStrikePosition' $null
  if($case.busy){Sky-Store 'm_lightningStrikePosition' (Vec3 5 70 8)}
  $weather.GetType().GetMethod('UpdateLightning',$flags).Invoke($weather,@([single](1./30)))|Out-Null
  $p=Sky-Read 'm_lightningStrikePosition';$trace+=,[ordered]@{time=$time;random=$random.State;position=$(if($p){V $p}else{$null});accepted=((Sky-Read 'm_lastLightningStrikeTime')-eq$time)}
 }
 $selections+=,[ordered]@{name=$case.name;seed=$case.seed;rain=[single]$case.rain;intensity=[single]$case.intensity;busy=[bool]$case.busy;dt=[single](1./30);chunks=$chunks;trace=$trace}
}
$doc=[ordered]@{format='LIGHTNING24/2';assemblies=$hashes;scope='Actual unmodified SubsystemSky.MakeLightningStrike and SubsystemWeather.UpdateLightning, body area grid, ComponentOnFire.SetOnFire, player stats, queued explosion requests, block debris construction and queued thunder. Controlled clocks/terrain/entities/listeners, one named tag per thunder directory. No method patching and no device audio output. Selection terrain: allocated columns top 64 with tower (4,5) top 90; absent columns top 0.';strikes=$output;selections=$selections}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();strikes=$output.Count;selections=$selections.Count}) -Depth 8))
