[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/materialaudio24'),[string]$PropertiesOutput,[switch]$SetupOnly)
$materialSetupOnly=$SetupOnly
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'export_on_fire_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
# The movement harness blanks impact names to suppress unrelated device I/O.
# Restore the actual loaded fields before inspecting or executing these methods.
$manager.GetMethod('LoadBlocksData',$sf).Invoke($null,@([IO.File]::ReadAllText((Join-Path $root 'assets/imported/BlocksData.txt'))))|Out-Null
foreach($name in @('SharpDX.dll','SharpDX.DXGI.dll','SharpDX.Direct3D11.dll','SharpDX.D3DCompiler.dll')){
 $path=Join-Path $PackageDirectory $name;$dest=Join-Path $runtime $name
 if(!(Test-Path -LiteralPath $dest)){[IO.File]::WriteAllBytes($dest,[IO.File]::ReadAllBytes($path))}
 if((Get-FileHash $path).Hash-ne(Get-FileHash $dest).Hash){throw "Wrong reference dependency $name"}
 [Reflection.Assembly]::LoadFrom($dest)|Out-Null
}
$game.GetType('Game.ContentManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$listContent=$game.GetType('Game.ContentManager').GetMethod('List',$sf,$null,[type[]]@([string]),$null)
$soundNode=$db.SelectSingleNode('//SubsystemTemplate[@Name="SoundMaterials"]')
$impactNames=[ordered]@{};$footstepNames=[ordered]@{}
foreach($p in $soundNode.SelectNodes('ParameterSet[@Name="ImpactSounds"]/Parameter')){$impactNames[$p.Name]=$p.Value}
foreach($p in $soundNode.SelectNodes('ParameterSet[@Name="FootstepSounds"]/Parameter')){$footstepNames[$p.Name]=$p.Value}
function Values-Of($pairs){$v=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));foreach($k in $pairs.Keys){$v.Add([string]$k,[object][string]$pairs[$k])};return ,$v}
function Setup-MaterialAudio([int]$pitchSeed=42,[int]$clipSeed=11){
 Setup-OnFire @{duration=0;cells=@();health=$false}
 Set-Property $exSub 'SubsystemFurnitureBlockBehavior' (New-ObjectOf 'Game.SubsystemFurnitureBlockBehavior')
 $script:materialAudio=New-ObjectOf 'Game.SubsystemSoundMaterials';Set-Field $materialAudio 'm_project' (Read-Field $exSub 'm_project')
 $values=[Activator]::CreateInstance($entities.GetType('TemplatesDatabase.ValuesDictionary'));$values.Add('ImpactSounds',(Values-Of $impactNames));$values.Add('FootstepSounds',(Values-Of $footstepNames))
 $loadArgs=[object[]]::new(1);$loadArgs[0]=$values
 $materialAudio.GetType().GetMethod('Load',$flags).Invoke($materialAudio,$loadArgs)|Out-Null
 Set-Field $materialAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($pitchSeed)))
 Set-Field $exAudio 'm_random' ([Activator]::CreateInstance($game.GetType('Game.Random'),@($clipSeed)))
 Set-Property $clock 'GameTimeFactor' ([single]1)
}
function Queued-Sounds {
 return ,@((Read-Field $exAudio 'm_queuedSounds')|ForEach-Object{[ordered]@{name=$_.Name;volume=$_.Volume;pitch=$_.Pitch;pan=$_.Pan;at=$_.Time}})
}
if($materialSetupOnly){return}
Setup-MaterialAudio
Add-Type -TypeDefinition @'
public static class OriginalMaterialGetters {
 public static string[] Probe<T>(System.Func<T,int,string> getter,T terrain,int id) {
  var a=new string[262144];for(int i=0;i<a.Length;i++)a[i]=getter(terrain,id|(i<<14))??"";
  for(int n=1;n<=a.Length;n*=2){bool ok=true;for(int i=n;i<a.Length;i++)if(a[i]!=a[i%n]){ok=false;break;}if(ok){var r=new string[n];System.Array.Copy(a,r,n);return r;}}
  throw new System.Exception("No exact getter period");
 }
}
'@
$profiles=@();$terrainType=$game.GetType('Game.SubsystemTerrain');$getterType=[Func``3].MakeGenericType($terrainType,[int],[string]);$probe=[OriginalMaterialGetters].GetMethod('Probe').MakeGenericMethod(@($terrainType))
foreach($id in 0..1023){if($blocks[$id].BlockIndex-ne$id){continue};$b=$blocks[$id];$method=$b.GetType().GetMethod('GetSoundMaterialName',$flags);$call=$method.CreateDelegate($getterType,$b);$names=$probe.Invoke($null,@($call,$exSub,[int]$id));$profiles+=,[ordered]@{id=$id;method=$method.DeclaringType.Name;names=@($names)}}
$directories=[ordered]@{};foreach($dir in @($impactNames.Values)+@($footstepNames.Values)|Select-Object -Unique){$directories[$dir]=@($listContent.Invoke($null,@([string]$dir))|ForEach-Object{$_.Name})}
$hashes['Database.xml']=(Get-FileHash (Join-Path $root 'assets/imported/Database.xml')).Hash.ToLowerInvariant()
$properties=[ordered]@{format='MATERIAL-AUDIO-PROPERTIES24/1';assemblies=$hashes;scope='Actual unmodified getters over all 262144 packed data values per registered block; empty furniture designs. Actual ContentManager.Initialize and List from embedded package, no invented directory tags.';blocks=$profiles;impacts=$impactNames;footsteps=$footstepNames;directories=$directories}
if(!$PropertiesOutput){$PropertiesOutput=Join-Path $root 'src/data/material-audio24.json'}
[IO.File]::WriteAllText($PropertiesOutput,(ConvertTo-Json -InputObject $properties -Depth 15 -Compress))
$output=@();$position=Vec3 2.25 65.75 -3.125
foreach($seed in @(0,1,42,-9217)){
 Setup-MaterialAudio $seed ($seed+17)
 foreach($profile in $profiles){foreach($loudness in @(0,0.5,1,2,4)){
  foreach($offset in @(@(0,0,0),@(3,4,0),@(3.0001,4,0),@(0,10,0),@(-40,1,5),@(400,0,0),$null)){
   $listeners=Read-Field $exAudio 'm_listenerPositions';$listeners.Clear();if($null-ne$offset){$listeners.Add(($position+(Vec3 $offset[0] $offset[1] $offset[2])))}
   (Read-Field $exAudio 'm_queuedSounds').Clear();Set-Field $clock 'm_gameTime' ([double]123.25)
   $pitchBefore=(Read-Field $materialAudio 'm_random').State;$clipBefore=(Read-Field $exAudio 'm_random').State
   $materialAudio.PlayImpactSound([int]$profile.id,$position,[single]$loudness)
   $output+=,[ordered]@{value=$profile.id;seed=$seed;loudness=[single]$loudness;position=(V $position);listener=$(if($listeners.Count){V $listeners[0]}else{$null});pitch_before=$pitchBefore;clip_before=$clipBefore;pitch_after=(Read-Field $materialAudio 'm_random').State;clip_after=(Read-Field $exAudio 'm_random').State;sounds=(Queued-Sounds)}
  }
 }}
 Write-Host "Executed original PlayImpactSound seed $seed"
}
$doc=[ordered]@{format='MATERIAL-AUDIO24/1';assemblies=$hashes;scope='Actual unmodified SoundMaterials.Load/PlayImpactSound and SubsystemAudio.PlayRandomSound/CalculateVolume/CalculateDelay, with real embedded content directory order. Queued records only; no source device playback claim. Sequential streams per seed include empty materials and zero loudness.';cases=$output}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));$raw=[IO.File]::ReadAllBytes($file);$stream=[IO.File]::Create($file+'.gz');$zip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::SmallestSize);$zip.Write($raw);$zip.Dispose();$stream.Dispose()
$manifest=[ordered]@{format='MATERIAL-AUDIO24/1';assemblies=$hashes;cases=$output.Count;profiles=$profiles.Count;getter_values=($profiles.Count*262144);sha256=(Get-FileHash $file).Hash.ToLowerInvariant()};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest -Depth 10))
