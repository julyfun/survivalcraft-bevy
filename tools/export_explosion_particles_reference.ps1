[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/explosion24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_movement_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_explosions.ps1')
Initialize-ReferenceExplosions
$pool=$exParticles;$random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $pool 'm_random' $random
$particles=Read-Field $pool 'm_particles';$indices=[Collections.Generic.Dictionary[object,int]]::new([Collections.Generic.ReferenceEqualityComparer]::Instance)
for($i=0;$i-lt$particles.Length;$i++){$indices.Add($particles[$i],$i)}
$groups=@(
 @{name='first';sets=,@(0,65,0,.9);ticks=0;dt=[single](1./30)},
 @{name='weaker_overwrites_same_point';sets=,@(0,65,0,.2);ticks=1;dt=[single](1./30)},
 @{name='expire';sets=@();ticks=30;dt=[single](1./30)},
 @{name='resurrect_keeps_inactive_alias';sets=,@(0,65,0,.7);ticks=0;dt=[single](1./30)},
 @{name='new_point_reuses_same_slot';sets=,@(1,65,0,.8);ticks=1;dt=[single](1./30)}
)
$fill=@();for($i=0;$i-lt2200;$i++){$fill+=,@(($i%40),66,([Math]::Floor($i/40)),([single](.1+($i%12)*.075)))}
$groups+=@{name='exhaust_pool_and_replace';sets=$fill;ticks=1;dt=[single](1./30)}
$weak=@();for($i=0;$i-lt100;$i++){$weak+=,@(($i%20),68,([Math]::Floor($i/20)),[single]0.001)}
$groups+=@{name='weak_replacement_candidates';sets=$weak;ticks=1;dt=[single](1./30)}
$groups+=@{name='advance_and_recycle';sets=@();ticks=30;dt=[single](1./30)}
$groups+=@{name='aliased_old_point';sets=,@(0,65,0,.95);ticks=1;dt=[single](1./30)}
$groups+=@{name='expire_all';sets=@();ticks=100;dt=[single](1./30)}
$rows=@()
foreach($group in $groups){
 foreach($s in $group.sets){$point=[Activator]::CreateInstance($engine.GetType('Engine.Point3'),@([int]$s[0],[int]$s[1],[int]$s[2]));$pool.SetExplosionCell($point,[single]$s[3])}
 for($t=0;$t-lt$group.ticks;$t++){$null=$pool.Simulate([single]$group.dt)}
 $active=@();for($i=0;$i-lt$particles.Length;$i++){$p=$particles[$i];if($p.IsActive){$active+=,[ordered]@{index=$i;position=@($p.Position.X,$p.Position.Y,$p.Position.Z);size=$p.Size.X;strength=$p.Strength;slot=$p.TextureSlot}}}
 $inactive=@((Read-Field $pool 'm_inactiveParticles')|ForEach-Object{$indices[$_]})
 $map=@();foreach($p in (Read-Field $pool 'm_particlesByPoint').GetEnumerator()){$map+=,@($p.Key.X,$p.Key.Y,$p.Key.Z,$indices[$p.Value])}
 $rows+=,[ordered]@{name=$group.name;sets=$group.sets;ticks=$group.ticks;dt=$group.dt;active=$active;inactive=$inactive;map=$map;random=$random.State;empty=(Read-Field $pool 'm_isEmpty')}
 Write-Host "Exported original explosion particles $($group.name): $($active.Count) active, $($map.Count) keys"
}
$data=[ordered]@{format='EP24/1';assemblies=$hashes;scope='Unmodified ExplosionParticleSystem.SetExplosionCell/Simulate; original 2000-particle pool, seeded RNG 42, CPU-only texture tag; no rendering.';groups=$rows}
$json=ConvertTo-Json -InputObject $data -Depth 20 -Compress;$bytes=[Text.Encoding]::UTF8.GetBytes($json)
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'particles.json'),$json)
$stream=[IO.File]::Create((Join-Path $OutputDirectory 'particles.json.gz'));$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize)
try{$zip.Write($bytes,0,$bytes.Length)}finally{$zip.Dispose();$stream.Dispose()}
$manifest=[ordered]@{format='EP24/1';assemblies=$hashes;groups=$rows.Count;sha256=(Get-FileHash (Join-Path $OutputDirectory 'particles.json')).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'particles-manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 12))
