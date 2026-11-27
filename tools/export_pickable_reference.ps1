# Actual original AddPickable/Update/Save, with CPU-only terrain and original components.
[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/pickables24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -Shapes -SetupOnly
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location) -TypeDefinition @'
public sealed class StablePickable : Game.Pickable {
 public int Identity;
 public override int GetHashCode() { return Identity; }
 public static Game.Pickable Copy(Game.Pickable p,int id) {
  return new StablePickable {Identity=id,Value=p.Value,Count=p.Count,Position=p.Position,Velocity=p.Velocity,CreationTime=p.CreationTime,Light=p.Light,ToRemove=p.ToRemove,FlyToPosition=p.FlyToPosition,StuckMatrix=p.StuckMatrix,SplashGenerated=p.SplashGenerated};
 }
}
'@
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return ,$f.GetValue($obj)};$t=$t.BaseType};throw "Missing $name"}
foreach($name in @('WaterSplashParticle','MagmaSplashParticle')){
 $texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Textures/$name",$texture))|Out-Null
}
function Matrix-Array($m){@($m.M11,$m.M12,$m.M13,$m.M14,$m.M21,$m.M22,$m.M23,$m.M24,$m.M31,$m.M32,$m.M33,$m.M34,$m.M41,$m.M42,$m.M43,$m.M44)}
function Snapshot($p){[ordered]@{value=$p.Value;count=$p.Count;position=@($p.Position.X,$p.Position.Y,$p.Position.Z);velocity=@($p.Velocity.X,$p.Velocity.Y,$p.Velocity.Z);creation_time=$p.CreationTime;fly_to=$(if($p.FlyToPosition){@($p.FlyToPosition.X,$p.FlyToPosition.Y,$p.FlyToPosition.Z)}else{$null});stuck=$(if($p.StuckMatrix){Matrix-Array $p.StuckMatrix}else{$null});splash=$p.SplashGenerated;removed=$p.ToRemove}}
function Prepare($case){
 $script:terrain=New-ObjectOf 'Game.Terrain';$script:sub=New-Blank 'Game.SubsystemTerrain';Set-Property $sub 'Terrain' $terrain
 if(!$case.unloaded){for($cx=-2;$cx -le 2;$cx++){for($cz=-2;$cz -le 2;$cz++){$chunk=$terrain.AllocateChunk($cx,$cz);$chunk.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),$(if($case.invalid){'InvalidContents4'}else{'Valid'}))}}}
 $boxes=@();if(!$case.no_floor){$boxes+=,@(-8,64,-8,8,64,8,3)};if($case.boxes){$boxes+=@($case.boxes)}
 foreach($b in $boxes){for($x=$b[0];$x -le $b[3];$x++){for($y=$b[1];$y -le $b[4];$y++){for($z=$b[2];$z -le $b[5];$z++){if($terrain.GetChunkAtCell($x,$z)){$terrain.SetCellValueFast($x,$y,$z,$b[6])}}}}}
 $script:time=New-Blank 'Game.SubsystemTime';Set-Field $time 'm_gameTimeDelta' ([single](1./30.))
 $script:info=New-Blank 'Game.SubsystemGameInfo';Set-Property $info 'TotalElapsedGameTime' ([double]$case.start_time)
 $script:audio=New-ObjectOf 'Game.SubsystemAudio';Set-Field $audio 'm_subsystemTime' $time
 $script:particles=New-ObjectOf 'Game.SubsystemParticles';$players=New-ObjectOf 'Game.SubsystemPlayers'
 $behaviors=New-ObjectOf 'Game.SubsystemBlockBehaviors';$bt=$game.GetType('Game.SubsystemBlockBehavior');$all=[Array]::CreateInstance($bt.MakeArrayType(),1024);for($i=0;$i -lt 1024;$i++){$all[$i]=[Array]::CreateInstance($bt,0)};Set-Field $behaviors 'm_blockBehaviorsByContents' $all
 $fire=New-ObjectOf 'Game.SubsystemFireBlockBehavior';Set-Property $fire 'SubsystemTerrain' $sub
 $fluid=New-ObjectOf 'Game.SubsystemWaterBlockBehavior';Set-Property $fluid 'SubsystemTerrain' $sub;Set-Property $fluid 'SubsystemTime' $time
 $script:picks=New-ObjectOf 'Game.SubsystemPickables';$script:rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42))
 foreach($pair in @(@('m_random',$rng),@('m_subsystemTerrain',$sub),@('m_subsystemPlayers',$players),@('m_subsystemTime',$time),@('m_subsystemGameInfo',$info),@('m_subsystemAudio',$audio),@('m_subsystemParticles',$particles),@('m_subsystemBlockBehaviors',$behaviors),@('m_subsystemFireBlockBehavior',$fire),@('m_subsystemFluidBlockBehavior',$fluid),@('m_subsystemExplosions',(New-ObjectOf 'Game.SubsystemExplosions')))){Set-Field $picks $pair[0] $pair[1]}
 $script:actors=@()
 foreach($pd in @($case.players)){
  if(!$pd){continue}
  $player=New-Blank 'Game.ComponentPlayer';$body=New-ObjectOf 'Game.ComponentBody';$p=$pd.position;$body.Position=Vec3 $p[0] $p[1] $p[2];$v=if($pd.velocity){$pd.velocity}else{@(0,0,0)};$body.Velocity=Vec3 $v[0] $v[1] $v[2]
  $health=New-Blank 'Game.ComponentHealth';Set-Property $health 'Health' ([single]$(if($pd.dead){0}else{1}));Set-Property $player 'ComponentHealth' $health;Set-Property $player 'ComponentBody' $body
  $miner=New-Blank 'Game.ComponentMiner';$inventory=New-ObjectOf 'Game.ComponentInventory';$slots=Read-Field $inventory 'm_slots';$slotType=$game.GetType('Game.ComponentInventoryBase').GetNestedType('Slot',[Reflection.BindingFlags]::NonPublic)
  for($i=0;$i -lt 26;$i++){$slots.Add([Activator]::CreateInstance($slotType));if($pd.full -and (!$pd.partial -or $i -ne 0)){$inventory.AddSlotItems($i,3,$blocks[3].MaxStacking)}}
  if($pd.partial){$inventory.AddSlotItems(0,[int]$case.value,[int]($blocks[$case.value -band 1023].MaxStacking-1))}
  Set-Property $miner 'Inventory' $inventory;Set-Property $player 'ComponentMiner' $miner
  $level=New-Blank 'Game.ComponentLevel';$data=New-Blank 'Game.PlayerData';$data.Level=[single]1;Set-Property $player 'PlayerData' $data;Set-Property $player 'ComponentLevel' $level;Set-Field $level 'm_componentPlayer' $player;Set-Field $level 'm_subsystemAudio' $audio;Set-Field $level 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
  (Read-Field $players 'm_componentPlayers').Add($player)
  $script:actors+=,[ordered]@{component=$player;inventory=$inventory;body=$body;input=$pd}
 }
 return ,$boxes
}
$cases=@(
 @{name='random_toss';ticks=180;position=@(0.5,67,0.5);value=9},
 @{name='airborne';ticks=60;position=@(0.5,80,0.5);velocity=@(2,0,1);no_floor=$true},
 @{name='floor_bounce';ticks=180;position=@(0.5,70,0.5);velocity=@(0,-3,0)},
 @{name='floor_fast_tangent';ticks=90;position=@(0.5,66,0.5);velocity=@(12,-5,0)},
 @{name='wall_x';ticks=90;position=@(0.5,66,0.5);velocity=@(15,3,0);boxes=,@(2,65,-8,2,70,8,3)},
 @{name='wall_z';ticks=90;position=@(0.5,66,0.5);velocity=@(0,3,-15);boxes=,@(-8,65,-2,8,70,-2,3)},
 @{name='slab';ticks=150;position=@(0.5,68,0.5);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,52)},
 @{name='stairs';ticks=150;position=@(0.25,68,0.75);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,49)},
 @{name='embedded_escape';ticks=90;position=@(0.5,65.5,0.5);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,3)},
 @{name='embedded_crushed';ticks=4;position=@(0.5,65.5,0.5);velocity=@(0,0,0);boxes=,@(-3,62,-3,3,68,3,3)},
 @{name='homing_fixed_point';ticks=100;position=@(0.5,65.75,0.5);velocity=@(0,0,0);fly_to=@(2.5,65.75,0.5)},
 @{name='stuck_supported';ticks=60;value=192;position=@(0.5,64.5,0.5);velocity=@(0,0,0);stuck=$true},
 @{name='stuck_support_removed';ticks=90;value=192;position=@(0.5,64.5,0.5);velocity=@(0,0,0);stuck=$true;remove_at=30},
 @{name='water_wood';ticks=240;value=9;position=@(0.5,67,0.5);velocity=@(0,0,0);boxes=,@(-4,65,-4,4,68,4,18)},
 @{name='water_stone';ticks=240;value=3;position=@(0.5,67,0.5);velocity=@(0,0,0);boxes=,@(-4,65,-4,4,68,4,18)},
 @{name='enter_water';ticks=240;value=9;position=@(0.5,72,0.5);velocity=@(0,-2,0);boxes=,@(-4,65,-4,4,68,4,18)},
 @{name='leave_water';ticks=180;value=9;position=@(1.5,67,0.5);velocity=@(12,1,0);boxes=,@(-4,65,-4,2,68,4,18)},
 @{name='enter_magma';ticks=90;position=@(0.5,72,0.5);velocity=@(0,-2,0);boxes=,@(-4,65,-4,4,68,4,92)},
 @{name='spawn_in_magma';ticks=90;position=@(0.5,67,0.5);velocity=@(0,0,0);boxes=,@(-4,65,-4,4,68,4,92)},
 @{name='fire_cell';ticks=5;position=@(0.5,65.2,0.5);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,104)},
 @{name='fire_adjacent';ticks=5;position=@(0.5,65.2,0.5);velocity=@(0,0,0);boxes=,@(1,65,0,1,65,0,(104 -bor (8 -shl 14)))},
 @{name='unloaded_frozen';ticks=30;position=@(0.5,67,0.5);velocity=@(2,3,0);unloaded=$true},
 @{name='invalid_chunk_frozen';ticks=30;position=@(0.5,67,0.5);velocity=@(2,3,0);invalid=$true},
 @{name='terrain_timeout';ticks=5;start_time=119.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='plant_timeout';value=19;ticks=5;start_time=119.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='food_timeout';value=131;ticks=5;start_time=479.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='egg_timeout';value=118;ticks=5;start_time=239.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='crowded_timeout';crowd=80;ticks=5;start_time=59.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='crowded_food_timeout';value=131;crowd=80;ticks=5;start_time=119.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='pickup_delay';value=9;count=3;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5)}},
 @{name='pickup_attraction';value=9;count=3;ticks=65;position=@(2,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5)}},
 @{name='pickup_full';value=9;count=3;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);full=$true}},
 @{name='pickup_dead';value=9;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);dead=$true}},
 @{name='pickup_race';value=9;count=3;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=@(@{position=@(0.5,65,0.5)},@{position=@(0.75,65,0.5)})},
 @{name='pickup_moving';value=9;count=3;ticks=80;position=@(2,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);velocity=@(1,0,0)}},
 @{name='pickup_partial_stack';value=9;count=3;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);partial=$true}},
 @{name='experience_pickup';value=248;count=4;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);full=$true}},
 @{name='painted_terrain_lives_longer';value=(3 -bor (1 -shl 14));ticks=5;start_time=119.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='unripe_pumpkin_timeout';value=(131 -bor (1 -shl 14));ticks=5;start_time=119.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='exactly_eighty_live_longer';crowd=79;ticks=5;start_time=59.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='unloaded_still_expires';unloaded=$true;ticks=5;start_time=119.95;position=@(0.5,65,0.5);velocity=@(0,0,0)},
 @{name='snow';ticks=150;position=@(0.5,68,0.5);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,61)},
 @{name='top_slab';ticks=150;position=@(0.5,68,0.5);velocity=@(0,0,0);boxes=,@(0,65,0,0,65,0,(52 -bor (1 -shl 14)))},
 @{name='level_three_wood';ticks=240;value=9;position=@(0.5,67,0.5);velocity=@(0,0,0);boxes=,@(-4,65,-4,4,68,4,(18 -bor (3 -shl 14)))},
 @{name='water_directional_flow';ticks=240;value=9;position=@(0.5,67,0.5);velocity=@(0,0,0);boxes=@(@(-4,65,-4,4,68,4,18),@(1,65,-4,1,68,4,(18 -bor (3 -shl 14))))},
 @{name='pickup_partial_full';value=9;count=3;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);full=$true;partial=$true}},
 @{name='experience_level_boundary';value=248;count=1000;ticks=35;position=@(0.5,65.75,0.5);velocity=@(0,0,0);players=,@{position=@(0.5,65,0.5);full=$true}}
)
$rows=@();$dt=[single](1./30.)
foreach($case in $cases){
 if(!$case.value){$case.value=3};if(!$case.ContainsKey('count')){$case.count=1}
 $boxes=Prepare $case;$p=$case.position;$v=if($case.ContainsKey('velocity')){Vec3 $case.velocity[0] $case.velocity[1] $case.velocity[2]}else{$null}
 $stuck=if($case.stuck){$engine.GetType('Engine.Matrix').GetMethod('CreateTranslation',[type[]]@($v3)).Invoke($null,@((Vec3 $p[0] $p[1] $p[2])))}else{$null}
 $item=$picks.AddPickable([int]$case.value,[int]$case.count,(Vec3 $p[0] $p[1] $p[2]),$v,$stuck)
 $item=[StablePickable]::Copy($item,1);(Read-Field $picks 'm_pickables')[0]=$item
 $item.CreationTime=0.;if($case.fly_to){$item.FlyToPosition=Vec3 $case.fly_to[0] $case.fly_to[1] $case.fly_to[2]}
 for($i=0;$i -lt [int]$case.crowd;$i++){$null=$picks.AddPickable([int]$case.value,1,(Vec3 10.5 65.5 10.5),(Vec3 0 0 0),$null)}
 $initial=Snapshot $item;$frames=@();$clock=[double]$case.start_time
 for($tick=1;$tick -le $case.ticks;$tick++){
  $clock+=[double]$dt;Set-Property $info 'TotalElapsedGameTime' $clock
  Set-Field $time 'm_gameTime' $clock
  $engine.GetType('Engine.Time').GetProperty('FrameStartTime',$sf).SetValue($null,$clock)
  if($case.remove_at -eq $tick){$terrain.SetCellValueFast(0,64,0,0)}
  foreach($a in $actors){if($a.input.velocity){$p=$a.input.position;$v=$a.input.velocity;$a.body.Position=Vec3 ($p[0]+$v[0]*$clock) ($p[1]+$v[1]*$clock) ($p[2]+$v[2]*$clock)}}
  try{$picks.Update($dt)}catch{throw "$($case.name) tick $tick : $($_.Exception.ToString())"}
  $inventories=@();foreach($a in $actors){$slots=@();for($i=0;$i -lt 26;$i++){$slots+=,@($a.inventory.GetSlotValue($i),$a.inventory.GetSlotCount($i))};$inventories+=,[ordered]@{slots=$slots;level=$a.component.PlayerData.Level}}
  $frames+=,[ordered]@{tick=$tick;time=$clock;present=(Read-Field $picks 'm_pickables').Contains($item);active_count=$picks.Pickables.Count;item=(Snapshot $item);inventories=$inventories;particles=(Read-Field $particles 'm_particleSystems').Count}
 }
 $save=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$game.GetType('Game.SubsystemPickables').GetMethod('Save',$flags).Invoke($picks,(,$save))|Out-Null
 $saveKeys=if($save['Pickables'].ContainsKey('0')){@($save['Pickables']['0'].Keys|Sort-Object)}else{@()}
 $playersInput=@();foreach($pd in @($case.players)){if($pd){$playersInput+=,[ordered]@{position=$pd.position;velocity=$(if($pd.velocity){$pd.velocity}else{@(0,0,0)});full=[bool]$pd.full;dead=[bool]$pd.dead;partial=[bool]$pd.partial}}}
 $rows+=,[ordered]@{name=$case.name;ticks=$case.ticks;start_time=[double]$case.start_time;unloaded=[bool]$case.unloaded;invalid=[bool]$case.invalid;crowd=[int]$case.crowd;boxes=$boxes;remove_at=[int]$case.remove_at;players=$playersInput;initial=$initial;generated_velocity=(!$case.ContainsKey('velocity'));random_state=$rng.State;frames=$frames;saved_fields=$saveKeys}
 Write-Host "Exported original pickable $($case.name)"
}
$metadata=@();for($i=0;$i -lt 1024;$i++){$b=$blocks[$i];$categoryMask=0;$foodMask=0;for($bit=0;$bit -lt 18;$bit++){$v=$i -bor (1 -shl ($bit+14));if($b.GetCategory($v) -ne $b.DefaultCategory){$categoryMask=$categoryMask -bor (1 -shl $bit)};if($b.DefaultCategory -eq 'Plants' -and $b.DefaultNutritionalValue -gt 0 -and $b.GetNutritionalValue($v) -eq 0){$foodMask=$foodMask -bor (1 -shl $bit)}};$metadata+=,[ordered]@{id=$i;category_mask=$categoryMask;non_food_mask=$foodMask;density=$b.Density;category=$b.DefaultCategory;nutrition=$b.DefaultNutritionalValue;egg=$game.GetType('Game.EggBlock').IsInstanceOfType($b);max_stack=$b.MaxStacking;tip=$b.ProjectileTipOffset}}
$randomSamples=@();foreach($seed in @(-1,0,42,9217)){
 $rng=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]$seed));Set-Field $picks 'm_random' $rng
 for($i=0;$i -lt 40;$i++){$p=$picks.AddPickable($(if($i -lt 32){9}else{248}),1,(Vec3 0 70 0),$null,$null);$randomSamples+=,[ordered]@{seed=$seed;index=$i;value=$p.Value;velocity=@($p.Velocity.X,$p.Velocity.Y,$p.Velocity.Z);state=$rng.State}}
}
foreach($name in @('BlocksData.txt','Models/Slab.bin','Models/Stairs.bin','Database.xml')){$hashes[$name]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes((Join-Path $root "assets/imported/$name")))).ToLowerInvariant()}
$result=[ordered]@{format='P24/1';version='2.4.40.8';assemblies=$hashes;scope='Actual AddPickable, Update and Save, original collision/fluid/inventory/level methods. Only GetHashCode identity of the primary Update object is overridden to stable server item ID 1; all clocks remain unshifted. Audio/particles/explosions are created/queued but not updated/drawn. Player body paths are inputs, not actor simulation. GPU textures are CPU-only references.';dt=$dt;metadata=$metadata;random_samples=$randomSamples;cases=$rows}
$properties=[ordered]@{format='PP24/1';assemblies=$hashes;items=$metadata};[IO.File]::WriteAllText((Join-Path $root 'src/data/pickable-properties24.json'),(ConvertTo-Json -InputObject $properties -Depth 10 -Compress))
$raw=ConvertTo-Json -InputObject $result -Depth 40 -Compress
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),$raw)
$bytes=[IO.File]::ReadAllBytes((Join-Path $OutputDirectory 'reference.json'))
$manifest=[ordered]@{format='P24/1';cases=$rows.Count;frames=($rows|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;assemblies=$hashes;sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
