[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/worldfire24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$cases=@()
foreach($cx in @([single]0,[single]-24,[single]-23.999998,[single]100)){
 Setup-Fire;$views=Read-Field $fire 'm_subsystemViews';$parts=Read-Field $fire 'm_subsystemParticles'
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Audio/Sizzles/Probe',[object]::new()))|Out-Null
 (Read-Field $exAudio 'm_listenerPositions').Clear();(Read-Field $exAudio 'm_listenerPositions').Add((Vec3 $cx 65 0))
 $camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewPosition' (Vec3 $cx 65 0);$widget=New-Blank 'Game.GameWidget';Set-Field $widget 'm_activeCamera' $camera;(Read-Field $views 'm_gameWidgets').Add($widget)
 $frames=@();$points=@();foreach($x in 0..19){$points+=,@($x,65,0)};$points+=,@(100,65,0)
 foreach($batch in 1..2){
  foreach($p in $points){$fire.GetType().GetMethod('QueueBurnAway',$flags).Invoke($fire,@([int]$p[0],[int]$p[1],[int]$p[2],[single]0))|Out-Null}
  Set-Field $time 'm_gameTime' ([double]($batch*5));Set-Field $time 'm_gameTimeDelta' ([single](1./30));$before=(Read-Field $parts 'm_particleSystems').Count;$beforeSounds=(Read-Field $exAudio 'm_queuedSounds').Count;$fire.Update([single](1./30));$added=(Read-Field $parts 'm_particleSystems').Count-$before
  $frames+=,[ordered]@{batch=$batch;count=$added;sounds=((Read-Field $exAudio 'm_queuedSounds').Count-$beforeSounds)}
 }
 $cases+=,[ordered]@{camera=@($cx,65,0);points=$points;frames=$frames}
}
$file=Join-Path $OutputDirectory 'budget.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='FIREBUDGET24/1';assemblies=$hashes;scope='Actual FireBlockBehavior.Update/QueueBurnAway, actual nearest-view distance and BurntDebris constructors; consecutive batches, strict 24m threshold and cap 15';cases=$cases}) -Depth 20 -Compress))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'budget-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;batches=8}) -Depth 10))
Write-Host 'Exported actual per-view burn-away particle budgets'
