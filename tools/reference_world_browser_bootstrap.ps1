# Run with Windows PowerShell/.NET Framework: it supports the original WinRT
# metadata during unmodified VersionsManager and content-reader discovery.
$root=Split-Path $PSScriptRoot
if(!$PackageDirectory){$PackageDirectory=(Get-AppxPackage -Name 20961CandyRufusGames.Survivalcraft2).InstallLocation}
$runtime=Join-Path $root 'target/reference-runtime'
[IO.Directory]::CreateDirectory($runtime)|Out-Null
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$hashes=[ordered]@{}
foreach($name in @('Engine.dll','EntitySystem.dll','Survivalcraft.exe','SharpDX.dll','SharpDX.DXGI.dll','SharpDX.Direct3D11.dll','SharpDX.D3DCompiler.dll')){
 $source=Join-Path $PackageDirectory $name;$dest=Join-Path $runtime $name
 $hash=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant();$hashes[$name]=$hash
 if(!(Test-Path -LiteralPath $dest)-or(Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant()-cne$hash){[IO.File]::WriteAllBytes($dest,[IO.File]::ReadAllBytes($source))}
}
if($hashes['Survivalcraft.exe']-cne'74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71'){throw 'Wrong original version'}
Add-Type -AssemblyName System.Xml.Linq
$engine=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'Engine.dll'))
$entities=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'EntitySystem.dll'))
$game=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'Survivalcraft.exe'))
foreach($name in @('SharpDX.dll','SharpDX.DXGI.dll','SharpDX.Direct3D11.dll','SharpDX.D3DCompiler.dll')){[Reflection.Assembly]::LoadFrom((Join-Path $runtime $name))|Out-Null}
$flags=[Reflection.BindingFlags]'Instance,Public,NonPublic';$sf=[Reflection.BindingFlags]'Static,Public,NonPublic'
function New-ObjectOf([string]$name){[Activator]::CreateInstance($game.GetType($name,$true))}
function New-Blank([string]$name){[Runtime.Serialization.FormatterServices]::GetUninitializedObject($game.GetType($name,$true))}
function Read-Field($obj,[string]$name){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){return $f.GetValue($obj)};$t=$t.BaseType};throw "Missing field $name"}
function Set-Field($obj,[string]$name,$value){$t=$obj.GetType();while($t){$f=$t.GetField($name,$flags);if($f){$f.SetValue($obj,$value);return};$t=$t.BaseType};throw "Missing field $name"}
function Vec2([single]$x,[single]$y){[Activator]::CreateInstance($engine.GetType('Engine.Vector2'),@($x,$y))}
$typeCache=$engine.GetType('Engine.Serialization.TypeCache');$typeCache.GetField('m_rescanAssemblies',$sf).SetValue($null,$false)
$loaded=$typeCache.GetField('m_loadedAssemblies',$sf).GetValue($null)
foreach($a in @([int].Assembly,$engine,$entities,$game)){if(!$loaded.Contains($a)){$loaded.Add($a)}}
$game.GetType('Game.ContentManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$converters=$engine.GetType('Engine.Serialization.HumanReadableConverter').GetField('m_humanReadableConvertersByType',$sf).GetValue($null)
foreach($t in $engine.GetTypes()+$game.GetTypes()){
 if($t.IsAbstract-or!$t.Name.EndsWith('HumanReadableConverter')){continue}
 foreach($a in $t.GetCustomAttributes($false)){if($a.GetType().FullName-eq'Engine.Serialization.HumanReadableConverterAttribute'){
  $converter=[Activator]::CreateInstance($t);foreach($key in $a.Types){$converters[$key]=$converter}
 }}
}
$scanned=$engine.GetType('Engine.Serialization.HumanReadableConverter').GetField('m_scannedAssemblies',$sf).GetValue($null)
foreach($a in $loaded){$null=$scanned.Add($a)}
