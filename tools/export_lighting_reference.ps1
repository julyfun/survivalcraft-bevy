[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/lighting-reference'),[switch]$MetadataOnly)
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_material_audio_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Add-Type -IgnoreWarnings -WarningAction SilentlyContinue -ReferencedAssemblies @($game.Location,$engine.Location,$entities.Location) -TypeDefinition @'
public static class OriginalTorchPlacement {
 public static int Place(Game.Block b,int value,int face) {
  var result = new Game.TerrainRaycastResult { CellFace = new Game.CellFace(-17,66,15,face) };
  return b.GetPlacementValue(null,null,value,result).Value;
 }
}
'@
$placements=@();foreach($face in -1..6){foreach($d in @(0,4,262143)){foreach($light in @(0,15)){$v=31-bor($d-shl14)-bor($light-shl10);$placements+=,[ordered]@{value=$v;face=$face;placed=[OriginalTorchPlacement]::Place($blocks[31],$v,$face)}}}}
$properties=@();$emissions=@();$kinds=[ordered]@{}
foreach($i in 0..1023){$b=$blocks[$i];$kind=$b.GetType().GetMethod('GetEmittedLightAmount').DeclaringType.Name;$kinds[$kind]=$true;$properties+=,[ordered]@{id=$i;transparent=$b.IsTransparent;attenuation=$b.LightAttenuation;emission=$b.DefaultEmittedLightAmount;kind=$kind}}
foreach($kind in $kinds.Keys){$b=@($blocks|Where-Object{$_.GetType().GetMethod('GetEmittedLightAmount').DeclaringType.Name-eq$kind})[0];$id=[Array]::IndexOf($blocks,$b);$call=$b.GetType().GetMethod('GetEmittedLightAmount').CreateDelegate([Func[int,int]],$b);foreach($d in @(0..255)+@(4095,4096,8191,8192,16383,16384,16385,32767,32768,65535,65536,131071,131072,262143)){foreach($light in @(0,15)){$value=$id-bor($light-shl10)-bor($d-shl14);$emissions+=,[ordered]@{value=$value;emitted=$call.Invoke($value)}}}}
# REA resolves the original RVA initializer tokens. InitializeArray reads those
# original module data blobs without entering Sky's unrelated GPU shader cctor.
$rea=Get-Content (Join-Path $root 'reference/rea/Lighting24-Survivalcraft.exe.json') -Raw|ConvertFrom-Json
$cctor=@($rea.methods|Where-Object{$_.declaring_type-eq'Game.SubsystemSky'-and$_.name-eq'.cctor'})[0];$skyArrays=@{};$rvaTokens=[ordered]@{}
foreach($name in @('normal','moonless')){$fieldName=if($name-eq'normal'){'m_lightValuesNormal'}else{'m_lightValuesMoonless'};$field=@($rea.fields|Where-Object{$_.declaring_type-eq'Game.SubsystemSky'-and$_.name-eq$fieldName})[0];$lastToken=$null;foreach($ins in $cctor.body.anchors){if($ins.opcode-eq'ldtoken'){$lastToken=$ins.operand};if($ins.opcode-eq'stsfld'-and$ins.operand-eq$field.token){$rvaTokens[$name]=$lastToken;break}}
 if(!$rvaTokens[$name]){throw "Missing original sky initializer for $name"};$a=[int[]]::new(6);$handle=$game.ManifestModule.ResolveField([Convert]::ToInt32($rvaTokens[$name],16)).FieldHandle;[Runtime.CompilerServices.RuntimeHelpers]::InitializeArray($a,$handle);$skyArrays[$name]=$a
}
$metadata=[ordered]@{items=$properties;normal=$skyArrays.normal;moonless=$skyArrays.moonless;sky_rva_tokens=$rvaTokens}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'properties.json'),(ConvertTo-Json -InputObject $metadata -Depth 12 -Compress))
if($MetadataOnly){Write-Host "Lighting metadata $($properties.Count) kinds $($kinds.Keys -join ',')";return}
$script:lightTerrain=$null;$script:lightUpdater=$null;$script:lightChunks=@()
function Setup-Light($case){
 if($null-ne$script:lightTerrain){$script:lightTerrain.Dispose()}
 $script:lightTerrain=New-ObjectOf 'Game.Terrain';$script:lightUpdater=New-Blank 'Game.TerrainUpdater';Set-Field $lightUpdater 'm_terrain' $lightTerrain
 $lf=$lightUpdater.GetType().GetField('m_lightSources',$flags);Set-Field $lightUpdater 'm_lightSources' ([Activator]::CreateInstance($lf.FieldType));$script:lightChunks=@()
 foreach($coord in $case.chunks){$c=$lightTerrain.AllocateChunk([int]$coord[0],[int]$coord[1]);$c.State=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'InvalidLight');$c.ThreadState=$c.State;$script:lightChunks+=,$c
  $cells=Read-Field $c 'Cells';if($case.fill){[Array]::Fill($cells,[int]$case.fill)}elseif(!$case.empty){for($x=0;$x-lt16;$x++){for($z=0;$z-lt16;$z++){[Array]::Fill($cells,[int]3,(256*($x+16*$z)),65)}}}
 }
 foreach($e in $case.edits){$lightTerrain.SetCellValueFast([int]$e[0],[int]$e[1],[int]$e[2],[int]$e[3])}
 if($case.climate){foreach($c in $lightChunks){foreach($x in 0..15){foreach($z in 0..15){$c.SetTemperatureFast($x,$z,(($x+$z)%16));$c.SetHumidityFast($x,$z,((3*$x+$z)%16))}}}}
}
function Call-Light([string]$name,$arguments){$lightUpdater.GetType().GetMethod($name,$flags).Invoke($lightUpdater,$arguments)|Out-Null}
$script:snapshotCount=0;$script:binary=[IO.MemoryStream]::new()
function Snapshot-Light([string]$phase){
 $offset=$binary.Position
 foreach($c in $lightChunks){$cells=Read-Field $c 'Cells';$shafts=Read-Field $c 'Shafts';foreach($a in @($cells,$shafts)){$raw=[byte[]]::new($a.Length*4);[Buffer]::BlockCopy($a,0,$raw,0,$raw.Length);$binary.Write($raw)}}
 $script:snapshotCount++;return [ordered]@{phase=$phase;offset=$offset;bytes=$binary.Position-$offset}
}
$near=@();foreach($x in -1..1){foreach($z in -1..1){$near+=,@($x,$z)}}
$cases=@()
foreach($sky in @(0,1,3,5,8,10,13,15)){$cases+=@{name="floor-$sky";sky=$sky;chunks=$near;edits=@()}}
$cases+=@{name='empty';sky=15;chunks=$near;empty=$true;edits=@()};$cases+=@{name='solid';sky=15;chunks=,@(0,0);fill=3;edits=@()}
# Exact declared voxel edits; all geometric and light operations below are original.
$roof=@();foreach($x in 2..13){foreach($z in 2..13){$roof+=,@($x,70,$z,3)}}
$water=@();foreach($y in 65..80){$water+=,@(8,$y,8,18)}
$leaves=@();foreach($y in 65..80){$leaves+=,@(8,$y,8,12)}
foreach($sky in @(0,3,15)){
 $cases+=@{name="roof-$sky";sky=$sky;chunks=$near;edits=$roof}
 $cases+=@{name="roof-torch-$sky";sky=$sky;chunks=$near;edits=$roof+(,@(8,66,8,31))}
 $cases+=@{name="water-$sky";sky=$sky;chunks=$near;edits=$water}
 $cases+=@{name="leaves-$sky";sky=$sky;chunks=$near;edits=$leaves+@(@(9,75,8,15),@(10,75,8,62))}
}
$cases+=@{name='negative-cross-edge';sky=0;chunks=$near;edits=@(@(-1,66,-1,31),@(15,66,0,31),@(0,66,15,31))}
$cases+=@{name='missing-neighbors';sky=15;chunks=,@(0,0);edits=$roof+(,@(0,66,0,31))}
$dynamic=@();$n=0;foreach($p in $properties|Where-Object{$_.kind-ne'Block'}){foreach($d in @(0,1,2,7,8,15,16,120,16384)){$dynamic+=,@((($n%32)-8),66,([Math]::Floor($n/32)+2),($p.id-bor($d-shl14)));$n++}}
$cases+=@{name='dynamic-emitters';sky=0;chunks=$near;edits=$dynamic}
$cases+=@{name='climate-preservation';sky=13;chunks=$near;climate=$true;edits=$roof}
$cases+=@{name='queue-cap';sky=0;chunks=,@(0,0);empty=$true;edits=@(@(8,66,8,31),@(4,80,4,31));cap=$true}
$rows=@()
foreach($case in $cases){Setup-Light $case;$snapshots=@((Snapshot-Light 'declared'))
 $sunlightError=$null
 try{foreach($c in $lightChunks){Call-Light 'GenerateChunkSunlightAndHeights' @($c,[int]$case.sky);$c.ThreadState=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'InvalidPropagatedLight')}}catch{if($case.name-ne'solid'-or$_.Exception.GetBaseException().GetType().FullName-ne'System.IndexOutOfRangeException'){throw};$sunlightError=$_.Exception.GetBaseException().GetType().FullName}
 $snapshots+=,(Snapshot-Light 'sunlight')
 if($sunlightError){$rows+=,[ordered]@{name=$case.name;sky=$case.sky;chunks=$case.chunks;snapshots=$snapshots;stages=@();error=$sunlightError};Write-Host "Observed original lighting boundary $($case.name): $sunlightError";continue}
 if($case.cap){Call-Light 'GenerateChunkLightSources' @($lightChunks[0]);$sources=Read-Field $lightUpdater 'm_lightSources';if($sources.Count-ne2){throw 'Expected two original emitter seeds'};$seeds=$sources.Array.Clone();$sources.Count=120001;[Array]::Clear($sources.Array);[Array]::Copy($seeds,1,$sources.Array,119999,1);[Array]::Copy($seeds,0,$sources.Array,120000,1);Call-Light 'PropagateLightSources' @();$snapshots+=,(Snapshot-Light 'propagated');$rows+=,[ordered]@{name=$case.name;sky=$case.sky;chunks=$case.chunks;snapshots=$snapshots;cap=120000;initial=120001;total=$sources.Count};Write-Host 'Executed original light propagation queue cap';continue}
 $stages=@();foreach($c in $lightChunks){$sources=Read-Field $lightUpdater 'm_lightSources';$sources.Count=0;Call-Light 'GenerateChunkLightSources' @($c);foreach($face in 0..3){Call-Light 'GenerateChunkEdgeLightSources' @($c,[int]$face)};$before=$sources.Count;Call-Light 'PropagateLightSources' @();$c.ThreadState=[Enum]::Parse($game.GetType('Game.TerrainChunkState'),'InvalidVertices1');$stages+=,[ordered]@{chunk=@($c.Coords.X,$c.Coords.Y);initial=$before;total=$sources.Count}}
 $snapshots+=,(Snapshot-Light 'propagated');$rows+=,[ordered]@{name=$case.name;sky=$case.sky;chunks=$case.chunks;snapshots=$snapshots;stages=$stages};Write-Host "Executed original lighting $($case.name)"
}
$raw=$binary.ToArray();$binary.Dispose();$path=Join-Path $OutputDirectory 'snapshots.bin';[IO.File]::WriteAllBytes($path,$raw);$fs=[IO.File]::Create($path+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$math=$engine.GetType('Engine.MathUtils');$round=$math.GetMethod('Round',[type[]]@([single])).CreateDelegate([Func[single,single]]);$lerp=$math.GetMethod('Lerp',[type[]]@([single],[single],[single])).CreateDelegate([Func[single,single,single,single]])
$skyLookups=@();foreach($i in 0..1000){$f=[single]($i/1000.);$index=[int]$round.Invoke($lerp.Invoke([single]0,[single]5,$f));$skyLookups+=,[ordered]@{intensity=$f;index=$index;normal=$metadata.normal[$index];moonless=$metadata.moonless[$index]}}
$doc=[ordered]@{format='LIGHTING24/1';assemblies=$hashes;scope='Unmodified TerrainUpdater sunlight/heights, sources, four edge passes and ordered capped propagation over explicitly declared original Terrain/TerrainChunk voxels and state progression. No methods patched. Each snapshot concatenates per declared chunk 65536 native little-endian int32 cells then 256 int32 shafts. Declared, sunlight and final phases. Scheduler/authority/transport are separately verified.';metadata=$metadata;torch_placements=$placements;sky_lookups=$skyLookups;emissions=$emissions;cases=$rows;snapshot_binary_sha256=(Get-FileHash $path).Hash.ToLowerInvariant()}
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$raw=[IO.File]::ReadAllBytes($file);$fs=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($fs,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($raw)}finally{$gz.Dispose();$fs.Dispose()}
$manifest=[ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();binary_sha256=(Get-FileHash $path).Hash.ToLowerInvariant();cases=$rows.Count;snapshots=$snapshotCount;properties=$properties.Count;emissions=$emissions.Count};[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject $manifest));$manifest|ConvertTo-Json
