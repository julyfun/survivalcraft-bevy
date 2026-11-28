[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/combat24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
. (Join-Path $PSScriptRoot 'reference_navigation.ps1')
. (Join-Path $PSScriptRoot 'reference_combat.ps1')
$traces=@()
foreach($case in @(@{name='bare-still'},@{name='bare-moving';velocity=@(.05,0,0)},@{name='bare-below-speed-boundary';velocity=@(.049999997,0,0)},@{name='iron-machete';tool=124},@{name='creative-machete';tool=124;creative=$true},@{name='iron-axe';tool=37},@{name='insufficient-level-input';tool=125;level=0},@{name='friendly-disabled';friendly_disabled=$true;tool=124},@{name='npc';npc=$true;power=1.75},@{name='zero-power';npc=$true;power=0},@{name='invulnerable';invulnerable=$true},@{name='strict-hit-clock';times=@(0.,.66,([double][single].66),.6600000263,1.32,1.3200000525,1.3200000526,2.)})){
 Setup-Combat $case;$frames=@();$dt=[single](1./30.);$time=[double]0
 $ticks=if($case.times){$case.times.Count}else{120}
 for($tick=1;$tick-le$ticks;$tick++){
  $time=if($case.times){[double]$case.times[$tick-1]}else{$time+[double]$dt};Set-Field $clock 'm_gameTime' $time;Set-Field $clock 'm_gameTimeDelta' $dt
  $body.Velocity=if($case.velocity){Vec3 $case.velocity[0] $case.velocity[1] $case.velocity[2]}else{Vec3 0 0 0}
  (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add($body.Position);(Read-Field $exAudio 'm_queuedSounds').Clear();(Read-Field $combatParticles 'm_particleSystems').Clear()
  $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]123)
  $combatMiner.Update($dt);$combatMiner.Hit($body,(Vec3 .5 66 1),(Vec3 0 0 -1))
  $frames+=,[ordered]@{tick=$tick;time=$time;state=(Combat-Snapshot)}
 }
 $traces+=,[ordered]@{case=(Ordered-NavCase $case);frames=$frames};Write-Host "Executed original melee $($case.name)"
}
$doc=[ordered]@{format='COMBAT24/1';assemblies=$hashes;scope='Actual unmodified Miner.Update/Hit/AttackBody, Health.Injure, ApplyImpulse, tool damage and queued audio. Declared stationary target and source clock; constructor RNG counter is declared for reproducible HitValue particles. No client/server or full controller/animal AI claim.';traces=$traces}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;frames=($traces|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 8))
