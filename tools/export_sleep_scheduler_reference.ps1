[CmdletBinding()]
param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/sleep-scheduler-reference-v1'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_sleep_reference.ps1') -OutputDirectory $OutputDirectory -SetupOnly
$courses=@()
foreach($fps in @(30,60,120)) {
 foreach($kinds in @(@('awake'),@('sleep'),@('sleep','awake'),@('sleep','sleep'),@('sleep','dead'))) {
  Setup-Sleep
  ($game.GetType('Game.DialogsManager').GetField('m_dialogs',$sf).GetValue($null)).Clear()
  $list=Read-Field $sleepPlayers 'm_componentPlayers';$list.Clear()
  foreach($kind in $kinds) {
   $p=New-Blank 'Game.ComponentPlayer';$h=New-ObjectOf 'Game.ComponentHealth';$s=New-ObjectOf 'Game.ComponentSleep';$g=New-Blank 'Game.ComponentGui'
   Set-Property $h 'Health' ([single]$(if($kind-eq'dead'){0}else{1}));Set-Field $s 'm_sleepFactor' ([single]$(if($kind-eq'sleep'){1}else{0}))
   $data=New-Blank 'Game.PlayerData';$widget=New-Blank 'Game.GameWidget';$gui=New-ObjectOf 'Game.CanvasWidget';Set-Property $widget 'GuiWidget' $gui
   Set-Field $data 'm_gameWidget' $widget;Set-Property $p 'PlayerData' $data;Set-Field $g 'm_componentPlayer' $p
   Set-Property $p 'ComponentHealth' $h;Set-Property $p 'ComponentSleep' $s;Set-Property $p 'ComponentGui' $g;$list.Add($p)
  }
  Set-Field $sleepUpdates 'm_subsystemTime' $clothingClock
  $sleepUpdates.UpdatesPerFrame=1
  $engine.GetType('Engine.Time').GetProperty('FrameDuration',$sf).SetValue($null,[single](1./$fps))
  $frames=@();$initial=$clothingClock.GameTime
  for($frame=0;$frame-lt120;$frame++) {
   # Execute the actual original scheduler, not a reimplementation of its loop.
   $sleepUpdates.Update()
   $frames+=,[ordered]@{frame=$frame;time=$clothingClock.GameTime;delta=$clothingClock.GameTimeDelta;updates=$sleepUpdates.UpdatesPerFrame;fixed=$clothingClock.FixedTimeStep}
  }
  $courses+=,[ordered]@{fps=$fps;players=$kinds;frames=$frames;reference_seconds=(120./$fps);game_seconds=($clothingClock.GameTime-$initial)}
 }
}
$doc=[ordered]@{format='SLEEP-SCHEDULER24/1';assemblies=$hashes;scope='Actual unmodified SubsystemUpdate.Update and SubsystemTime.NextFrame. Explicit controlled engine FrameDuration and living/sleeping player factors; empty other updateable list. This is scheduler execution, not original world simulation, native presentation or measured wall-clock FPS.';courses=$courses}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),(ConvertTo-Json -InputObject $doc -Depth 15 -Compress))
$courses|ForEach-Object{Write-Output ("fps={0}, players={1}, game/reference={2}" -f $_.fps,($_.players-join','),($_.game_seconds/$_.reference_seconds))}
