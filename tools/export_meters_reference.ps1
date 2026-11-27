[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/thermal24'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_thermal_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
function Snapshot-Meters($tick){
 $values=@();foreach($kv in (Read-Field $meters 'm_thermometersByPoint').GetEnumerator()){$values+=,@($kv.Key.X,$kv.Key.Y,$kv.Key.Z,$kv.Value)}
 $queue=Read-Field $meters 'm_thermometersToSimulate';$copy=@();for($i=0;$i-lt$queue.Count;$i++){$p=$queue.Array[$i];$copy+=,@($p.X,$p.Y,$p.Z)}
 return [ordered]@{tick=$tick;readings=$values;copy=$copy;index=(Read-Field $meters 'm_thermometersToSimulateIndex');meter0=$exTerrain.GetCellValue(0,65,0)}
}
$output=@()
foreach($count in @(0,1,2,3,4,5,8,17)){
 Setup-Thermal @{boxes=@()};$dt=[single](1./30);$elapsed=[double]0;$frames=@()
 Set-Field $exSub 'm_subsystemPickables' (Read-Field $ex 'm_subsystemPickables');Set-Field $exSub 'm_subsystemViews' (New-ObjectOf 'Game.SubsystemGameWidgets')
 $one=[Array]::CreateInstance($game.GetType('Game.SubsystemBlockBehavior'),1);$one[0]=$meters;foreach($id in @(120,121)){(Read-Field $exBehaviors 'm_blockBehaviorsByContents')[$id]=$one}
 foreach($x in 0..($count-1)){if($count-eq0){break};$exTerrain.SetCellValueFast($x,65,-1,3);$exSub.ChangeCell($x,65,0,120)}
 $exTerrain.SetCellValueFast(-1,65,0,3)
 $exSub.ProcessModifiedCells()
 for($tick=0;$tick-le700;$tick++){
  if($tick-eq10){Set-Property $sky 'SkyLightIntensity' ([single]0)}
  if($tick-eq50-and$count-ge2){$exSub.ChangeCell(1,65,0,0)}
  if($tick-eq80-and$count-ge2){$exSub.ChangeCell(1,65,0,120)}
  if($tick-eq90-and$count-gt0){$exSub.ChangeCell(0,65,0,(120-bor(1-shl14)))}
  if($tick-eq100-and$count-gt0){$exSub.ChangeCell(-1,65,0,0)}
  if($tick-eq110){$meters.OnChunkDiscarding($exTerrain.GetChunkAtCoords(0,0))}
  if($tick-gt0){$elapsed += [double]$dt;Set-Field $clock 'm_gameTime' $elapsed;Set-Field $clock 'm_gameTimeDelta' $dt;$meters.Update($dt)}
  $exSub.ProcessModifiedCells()
  if($tick%5-eq0-or$tick-in@(1,49,79,89,99,109,111)){$frames+=,(Snapshot-Meters $tick)}
 }
 $output+=,[ordered]@{count=$count;dt=$dt;frames=$frames};Write-Host "Exported original thermometer update schedule count=$count"
}
$file=Join-Path $OutputDirectory 'meters.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject ([ordered]@{format='METERS24/1';assemblies=$hashes;scope='Actual Load/terrain callbacks/Update/support destruction/discard and original temperature calculation; counts exercise integer scheduling division, copied removed points, dictionary reuse';cases=$output}) -Depth 25 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'meters-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{assemblies=$hashes;sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$output.Count;snapshots=($output|ForEach-Object{$_.frames.Count}|Measure-Object -Sum).Sum}) -Depth 10))
