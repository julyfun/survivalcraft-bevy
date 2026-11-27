[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/weathersplash24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_splash_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
foreach($name in @('RainSplashParticle','SnowParticle')){$texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'));$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Textures/$name",$texture))|Out-Null}
Set-Field $camera 'm_viewPosition' (Vec3 0.5 67 3.5);Set-Field $camera 'm_viewDirection' (Vec3 0.2 -0.3 -0.9);Set-Field $camera 'm_viewUp' (Vec3 0 1 0)
$color=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@([int]137,[int]203,[int]211,[int]239))
function Finite($v){if([single]::IsFinite([single]$v)){return [single]$v};return $null}
function Snapshot-Particle($p,[int]$index,[bool]$snow){
 $out=[ordered]@{index=$index;active=$p.IsActive;position=@($p.Position.X,$p.Position.Y,$p.Position.Z);size=@((Finite $p.Size.X),(Finite $p.Size.Y));color=(RGBA $p.Color);slot=$p.TextureSlot;flip_x=$p.FlipX;flip_y=$p.FlipY;billboard=[int]$p.BillboardingMode;ttl=$p.TimeToLive;base_color=(RGBA $p.BaseColor);fade=$p.FadeFactor}
 if(!$snow){$out.velocity=@($p.Velocity.X,$p.Velocity.Y,$p.Velocity.Z);$out.duration=$p.Duration;$out.base_size=@($p.BaseSize1,$p.BaseSize2);$out.gravity=$p.Gravity}
 return $out
}
function New-Splash([bool]$snow){
 $system=New-ObjectOf $(if($snow){'Game.SnowSplashParticleSystem'}else{'Game.RainSplashParticleSystem'});Set-Field $system 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42)))
 $particles=New-ObjectOf 'Game.SubsystemParticles';Set-Field $system 'SubsystemParticles' $particles;return $system
}
function Add-Splash($system,[bool]$snow,[int]$value,[int]$n){
 $pos=Vec3 ([single](0.2+0.07*($n%5))) ([single]65.03) ([single](0.1+0.09*($n%7)))
 if($snow){$system.AddSplash($value,$pos,(Vec2 0.07 0.09),$color,($n%16))}else{$system.AddSplash($value,$pos,$color)}
}
$cases=@()
foreach($snow in @($false,$true)){foreach($name in @('water','solid','snow_block','air','magma','reuse','capacity')){
 $system=New-Splash $snow;$rng=Read-Field $system 'm_random';$particles=Read-Field $system 'm_particles';$renderer=$system.SubsystemParticles.PrimitivesRenderer;$seen=[Collections.Generic.HashSet[int]]::new();$frames=@()
 foreach($tick in 0..89){
  $value=switch($name){'water'{18};'solid'{3};'snow_block'{61};'air'{0};'magma'{92};default{if($tick-lt20){18}elseif($tick-lt40){3}elseif($tick-lt60){0}else{18}}}
  $count=if($tick-eq0-and$name-eq'capacity'){170}elseif($tick%9-eq0-and$name-ne'capacity'){1}else{0}
  foreach($n in 0..($count-1)){if($count-gt0){Add-Splash $system $snow $value ($tick+$n)}}
  for($i=0;$i-lt$particles.Length;$i++){if($particles[$i].IsActive){$null=$seen.Add($i)}}
  $dt=[single]$(if($tick%31-eq0){0.25}elseif($tick%47-eq0){-0.01}else{1./30});$system.Simulate($dt)|Out-Null;$renderer.Clear();$system.Draw($camera)
  $state=@();foreach($i in ($seen|Sort-Object)){$state+=,(Snapshot-Particle $particles[$i] $i $snow)}
  $frames+=,[ordered]@{tick=$tick;dt=$dt;value=$value;count=$count;particles=$state;system_active=(Read-Field $system 'm_isActive');random=$rng.State;vertices=(Capture-Batch $renderer)}
 }
 $cases+=,[ordered]@{name=$name;snow=$snow;seed=42;capacity=$particles.Length;frames=$frames};Write-Host "Captured original weather splash $snow $name"
}}
$probes=@();foreach($snow in @($false,$true)){foreach($value in 0..1023){
 $system=New-Splash $snow;Add-Splash $system $snow $value 0;$p=(Read-Field $system 'm_particles')[0];$before=Snapshot-Particle $p 0 $snow;$beforeRandom=(Read-Field $system 'm_random').State;$system.Simulate([single](1./30))|Out-Null
 $probes+=,[ordered]@{snow=$snow;value=$value;before=$before;before_random=$beforeRandom;after=(Snapshot-Particle $p 0 $snow);after_random=(Read-Field $system 'm_random').State}
}}
$doc=[ordered]@{format='WEATHERSPLASH24/1';assemblies=$hashes;scope='Actual RainSplash/SnowSplash AddSplash, Simulate and generic ParticleSystem.Draw with real seeded RNG, original block metadata, controlled camera/color. All retained touched slots and queued vertices are captured. NaN sizes in inactive unsupported-surface slots are represented by null, not repaired.';color=(RGBA $color);camera=@(0.5,67,3.5);forward=@([single]0.2,[single]-0.3,[single]-0.9);cases=$cases;probes=$probes}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;frames=($cases|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum;probes=$probes.Count}) -Depth 10))
