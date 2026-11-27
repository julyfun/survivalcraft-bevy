# CPU-only content initialization; original database, egg, clothing and recipe methods run unchanged.
function Initialize-ReferenceItems {
 # Replace only UWP package assembly discovery with the exact already loaded CPU assemblies.
 $loaded=$engine.GetType('Engine.Serialization.TypeCache').GetField('m_loadedAssemblies',$sf).GetValue($null)
 foreach($a in @([int].Assembly,$engine,$entities,$game)){if(!$loaded.Contains($a)){$loaded.Add($a)}}
 try{$types=$engine.GetTypes()}catch{$types=$_.Exception.InnerException.Types|Where-Object{$_}}
 $types+=@($game.GetType('Game.EntityReferenceHumanReadableConverter'),$game.GetType('Game.FloatCurve'))
 foreach($type in $types) {
  if($type.IsAbstract -or !$type.Name.EndsWith('HumanReadableConverter')){continue}
  foreach($a in $type.GetCustomAttributes($false)) {
   if($a.GetType().FullName -eq 'Engine.Serialization.HumanReadableConverterAttribute') {
    $converter=[Activator]::CreateInstance($type);foreach($key in $a.Types){$converters[$key]=$converter}
   }
  }
 }
 $scanned=$engine.GetType('Engine.Serialization.HumanReadableConverter').GetField('m_scannedAssemblies',$sf).GetValue($null)
 foreach($a in $loaded){$null=$scanned.Add($a)}
 $cache=$engine.GetType('Engine.Content.ContentCache').GetMethod('Set')
 foreach($name in @('Database','CraftingRecipes','Clothes')) {
  $xml=[System.Xml.Linq.XElement]::Parse([IO.File]::ReadAllText((Join-Path $root "assets/imported/$name.xml")))
  $cache.Invoke($null,@($name,$xml))|Out-Null
 }
 # Validate conversions without XmlUtils swallowing the underlying failure.
 $dbxml=[System.Xml.Linq.XElement]::Parse([IO.File]::ReadAllText((Join-Path $root 'assets/imported/Database.xml')))
 $convert=$engine.GetType('Engine.Serialization.HumanReadableConverter').GetMethod('ConvertFromString',$sf,$null,[type[]]@([type],[string]),$null)
 foreach($node in $dbxml.Descendants('Parameter')){if($node.Attribute('Type')){
  $t=$engine.GetType('Engine.Serialization.TypeCache').GetMethod('FindType').Invoke($null,@($node.Attribute('Type').Value,$false,$true))
  try{$null=$convert.Invoke($null,@($t,$node.Attribute('Value').Value))}catch{throw "Parameter $($node.Attribute('Name').Value) $t : $($_.Exception.GetBaseException())"}
 }}
 $dbm=$game.GetType('Game.DatabaseManager');$dbm.GetMethod('Initialize').Invoke($null,@())|Out-Null
 . (Join-Path $PSScriptRoot 'reference_shapes.ps1')
 $male=$dbm.GetMethod('FindEntityValuesDictionary').Invoke($null,@('MalePlayer',$true))
 $models=@('Egg',($male['HumanModel']['ModelName']-replace '^Models/',''),($male['OuterClothingModel']['ModelName']-replace '^Models/',''))|Select-Object -Unique
 Initialize-ReferenceShapes -ExtraModels $models -ExtraOnly
 $blocks[118].Initialize()
 [xml]$clothes=[IO.File]::ReadAllText((Join-Path $root 'assets/imported/Clothes.xml'))
 foreach($node in $clothes.DocumentElement.ChildNodes) {
  if($node.TextureName) {
   $texture=[Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject($engine.GetType('Engine.Graphics.Texture2D'))
   $cache.Invoke($null,@([string]$node.TextureName,$texture))|Out-Null
  }
 }
 $blocks[203].Initialize()
 $game.GetType('Game.CraftingRecipesManager').GetMethod('Initialize').Invoke($null,@())|Out-Null
 foreach($name in @('Database.xml','Clothes.xml','CraftingRecipes.xml','BlocksData.txt')+@($models|ForEach-Object{"Models/$_.bin"})) {
  $hashes[$name]=(Get-FileHash (Join-Path $root "assets/imported/$name")).Hash.ToLowerInvariant()
 }
}
