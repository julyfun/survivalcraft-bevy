[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/bomb-reference'))
$ErrorActionPreference='Stop'
trap {Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_throwable_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$rows=@()
foreach($id in @(201,228,118,79)){foreach($age in @(0.,4.999999,5.,5.000001,6.)){foreach($time in @(10.01,10.099999999,10.1,10.100000001,10.11,10.2)){
 Aim-Setup @{value=$id;weapon='Throwable';velocity=@(0,0,0);strength=1}
 Set-Field $aimProjectile 'm_subsystemParticles' $combatParticles
 $bomb=New-ObjectOf 'Game.SubsystemBombBlockBehavior';Set-Field $bomb 'm_subsystemGameInfo' $navInfo;Set-Field $bomb 'm_subsystemTime' $clock;Set-Field $bomb 'm_subsystemProjectiles' $aimProjectile;Set-Field $bomb 'm_subsystemBlockBehaviors' $exBehaviors;Set-Field $bomb 'm_subsystemExplosions' $ex
 $all=Read-Field $exBehaviors 'm_blockBehaviorsByContents';foreach($v in @(201,228)){$a=[Array]::CreateInstance($game.GetType('Game.SubsystemBlockBehavior'),1);$a[0]=$bomb;$all[$v]=$a}
 $p=New-ObjectOf 'Game.Projectile';$p.Value=$id;$p.Position=Vec3 -1.1 65.8 3.3;$p.CreationTime=100.;$p.ProjectileStoppedAction=[Enum]::ToObject($game.GetType('Game.ProjectileStoppedAction'),0)
 $bomb.GetType().GetMethod('ScanProjectile',$flags).Invoke($bomb,@($p))|Out-Null
 $registered=(Read-Field $bomb 'm_projectiles').Count
 $trail=if($p.TrailParticleSystem){[ordered]@{size=(Read-Field $p.TrailParticleSystem 'm_size');duration=(Read-Field $p.TrailParticleSystem 'm_maxDuration');offset=(V $p.TrailOffset)}}else{$null}
 Set-Field $clock 'm_gameTime' ([double]$time);Set-Field $clock 'm_gameTimeDelta' ([single](1./30.));Set-Property $navInfo 'TotalElapsedGameTime' ([double](100.+$age))
 $bomb.Update([single](1./30.))
 $rows+=,[ordered]@{value=$id;age=$age;elapsed=$navInfo.TotalElapsedGameTime;time=$time;dt=[single](1./30.);registered=$registered;stop=[int]$p.ProjectileStoppedAction;trail=$trail;removed=$p.ToRemove;explosions=(Get-ExplosionRequests)}
}}}
$doc=[ordered]@{format='BOMB24/1';assemblies=$hashes;scope='Unmodified Bomb.ScanProjectile and Update with actual smoke-trail construction, source periodic clock and TryExplodeBlock queue. Declared projectile, clock and elapsed time; downstream explosion physics is covered by existing explosion fixtures.';rows=$rows}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();rows=$rows.Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
