[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/vital-stats-reference'),[switch]$SetupOnly)
$vitalStatsSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_}
. (Join-Path $PSScriptRoot 'export_sleep_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
Setup-Sleep
# A real offscreen D3D11 WARP device loads the unchanged original font and shader.
$dx=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.dll'));$dx11=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.Direct3D11.dll'))
$deviceType=$dx11.GetType('SharpDX.Direct3D11.Device');$driver=$dx.GetType('SharpDX.Direct3D.DriverType');if(!$driver){$driver=$dx11.GetType('SharpDX.Direct3D.DriverType')}
$native=$deviceType.GetConstructor([type[]]@($driver)).Invoke(@([Enum]::Parse($driver,'Warp')))
$query=$deviceType.GetMethods()|Where-Object{$_.Name-eq'QueryInterface'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq0}|Select-Object -First 1
$device2=$query.MakeGenericMethod($dx11.GetType('SharpDX.Direct3D11.Device2')).Invoke($native,@());$wrapper=$engine.GetType('Engine.Graphics.Wrapper');$wrapper.GetField('Device',$sf).SetValue($null,$device2);$wrapper.GetField('Context',$sf).SetValue($null,$device2.ImmediateContext2)

function Vec2([single]$x,[single]$y){return [Activator]::CreateInstance($engine.GetType('Engine.Vector2'),@($x,$y))}
function Color4([int]$r,[int]$g,[int]$b,[int]$a){return [Activator]::CreateInstance($engine.GetType('Engine.Color'),@($r,$g,$b,$a))}
$white=Color4 255 255 255 255
$fontMap=@{}
foreach($size in 12,18,24,32,'18u'){
 $stream=[IO.File]::OpenRead((Join-Path $root "assets/imported/Fonts/Pericles$size.bin"))
 try{$font=$engine.GetType('Engine.Content.BitmapFontContentReader').GetMethod('ReadBitmapFont').Invoke($null,@($stream))}finally{$stream.Dispose()}
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Fonts/Pericles$size",$font))|Out-Null;$fontMap[$size]=$font
}
$engine.GetType('Engine.Media.BitmapFont').GetField('m_debugFont',$sf).SetValue($null,$fontMap[24])

# Register unchanged CPU content readers explicitly; UWP assembly discovery is unavailable here.
$readers=$engine.GetType('Engine.Content.ContentCache').GetField('m_contentReadersByTypeName',$sf).GetValue($null)
foreach($name in @('XElement','String','Texture','BitmapFont','Shader')){
 $type=$engine.GetType("Engine.Content.${name}ContentReader");$instance=[Activator]::CreateInstance($type)
 foreach($attr in $type.GetCustomAttributes($false)){if($attr.GetType().FullName-eq'Engine.Content.ContentReaderAttribute'){$readers[$attr.ContentTypeName]=$instance}}
}
$game.GetType('Game.ContentManager').GetMethod('Initialize',$sf).Invoke($null,@())|Out-Null
$game.GetType('Game.TextureAtlasManager').GetField('m_subtextures',$sf).GetValue($null).Clear()
$game.GetType('Game.TextureAtlasManager').GetMethod('LoadAtlases',$sf).Invoke($null,@())|Out-Null
Set-Property $clothingPlayer.PlayerData 'Name' 'Source Player'
Set-Field $vitalHealth 'm_componentCreature' $clothingPlayer
Set-Field $vitalHealth 'm_componentPlayer' $clothingPlayer
Set-Field $vitalHealth 'm_subsystemTimeOfDay' $sleepDay
$widget=[Activator]::CreateInstance($game.GetType('Game.VitalStatsWidget'),@($clothingPlayer))
$widget.Update()
$game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($widget,@((Vec2 614 382)))|Out-Null
$game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($widget,@((Vec2 0 0),(Vec2 614 382)))|Out-Null
$layout=@()
foreach($name in @('TitleLabel','HealthLink','StaminaLink','SleepLink','FoodLink','WetnessLink','TemperatureLink','ExperienceLink','StrengthLink','ResilienceLink','SpeedLink','HungerLink','InsulationLink','HealthValueBar','StaminaValueBar','FoodValueBar','SleepValueBar','TemperatureValueBar','WetnessValueBar','ExperienceValueBar','ChokeButton')){
 $w=$widget.Children.Find($name,$null,$true)
 $p=$w.GlobalTransform.Translation
 $layout+=,[ordered]@{name=$name;position=@($p.X,$p.Y);size=@($w.ActualSize.X,$w.ActualSize.Y);desired=@($w.DesiredSize.X,$w.DesiredSize.Y)}
}
if($vitalStatsSetupOnly){return}
function Finite([single]$v){if([single]::IsInfinity($v)-or[single]::IsNaN($v)){return $null};return $v}
function Factor-List([string]$method){
 $type=[Collections.Generic.List``1].MakeGenericType($game.GetType('Game.ComponentLevel+Factor'));$list=[Activator]::CreateInstance($type)
 $parameters=[object[]]::new(1);$parameters[0]=$list;$total=$metaLevel.GetType().GetMethod($method).Invoke($metaLevel,$parameters)
 $rows=@($list|ForEach-Object{[ordered]@{description=$_.Description;value=(Finite $_.Value)}})
 return [ordered]@{total=(Finite $total);rows=$rows}
}
$cases=@();$index=0
foreach($mode in 0..5){foreach($female in @($false,$true)){foreach($lv in .5,1.,10.75,21.999,33.5){foreach($st in 0.,.125,1.){foreach($d in 0,1,6,15){
 Set-Field $clothingPlayer.PlayerData 'm_playerClass' ([Enum]::ToObject($game.GetType('Game.PlayerClass'),[int]$female));$clothingPlayer.PlayerData.Level=[single]$lv
 $clothingInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode)
 Set-Property $vitals 'Stamina' ([single]$st)
 Set-Property $vitals 'Food' ([single](@(-.1,0,.12345,.9,1,1.1)[$index%6]))
 Set-Property $vitals 'Sleep' ([single](@(0,.05,.3,.99,1,1.1)[$index%6]))
 Set-Property $vitals 'Temperature' ([single](@(-1,0,6,12,24,25)[$index%6]))
 Set-Property $vitals 'Wetness' ([single](@(-1,0,.12345,.5,1,2)[$index%6]))
 Set-Property $vitalHealth 'Health' ([single](@(0,.05,.5,.9999,1,1.1)[$index%6]))
 Set-Field $metaSick 'm_sicknessDuration' ([single][int](($d-band1)-ne0));Set-Field $metaSick 'm_pukeParticleSystem' $(if($d-band2){New-Blank 'Game.PukeParticleSystem'}else{$null})
 Set-Field $metaFlu 'm_fluDuration' ([single][int](($d-band4)-ne0));Set-Field $metaFlu 'm_coughDuration' ([single][int](($d-band8)-ne0))
 $all=[ordered]@{}
 foreach($key in 'Strength','Resilience','Speed','Hunger'){
  $all[$key]=Factor-List "Calculate${key}Factor"
  $value=$metaLevel.GetType().GetMethod("Calculate${key}Factor").Invoke($metaLevel,@($null));Set-Property $metaLevel "${key}Factor" ([single]$value)
 }
 $widget.Update();$bars=[ordered]@{};$labels=[ordered]@{}
 foreach($key in 'Health','Stamina','Food','Sleep','Temperature','Wetness','Experience'){$bars[$key]=(Read-Field $widget "m_$($key.ToLower())ValueBar").Value}
 foreach($key in 'Strength','Resilience','Speed','Hunger','Insulation'){$labels[$key]=(Read-Field $widget "m_$($key.ToLower())Label").Text}
 $cases+=,[ordered]@{mode=$mode;female=$female;level=$clothingPlayer.PlayerData.Level;stamina=$vitals.Stamina;food=$vitals.Food;rest=$vitals.Sleep;temperature=$vitals.Temperature;wetness=$vitals.Wetness;health=$vitalHealth.Health;insulation=$clothing.Insulation;diseases=$d;title=(Read-Field $widget 'm_titleLabel').Text;bars=$bars;labels=$labels;factors=$all}
 $index++
}}}}}
Write-Host "Executed $($cases.Count) original widget updates and factor lists"
Set-Field $metaSick 'm_sicknessDuration' ([single]0);Set-Field $metaSick 'm_pukeParticleSystem' $null;Set-Field $metaFlu 'm_fluDuration' ([single]0);Set-Field $metaFlu 'm_coughDuration' ([single]0)
$clothingPlayer.PlayerData.Level=[single]10.75;Set-Property $vitals 'Stamina' ([single]0.125)
$garments=@();$metadata=$game.GetType('Game.ClothingBlock').GetField('m_clothingData',$sf).GetValue($null)
$sets=[Collections.Generic.List[object]]::new();$sets.Add(@())
foreach($g in $metadata){$sets.Add(@(203-bor($g.Index-shl14)))}
$sets.Add(@(@(18,6,7,26,8)|ForEach-Object{203-bor($_-shl14)}));$sets.Add(@(@(32,37,1,0,26,29)|ForEach-Object{203-bor($_-shl14)}))
foreach($values in $sets){
 foreach($slot in 0..3){$vs=[int[]]@($values|Where-Object{[int]$metadata[(($_-shr14)-band255)].Slot-eq$slot});$clothingType.GetMethod('SetClothes').Invoke($clothing,@([Enum]::ToObject($slotType,$slot),$vs))|Out-Null}
 $widget.Update()
 $garments+=,[ordered]@{values=@($values);female=$true;level=$clothingPlayer.PlayerData.Level;stamina=$vitals.Stamina;mode=[int]$clothingInfo.WorldSettings.GameMode;insulation=$clothing.Insulation;insulation_text=(Read-Field $widget 'm_insulationLabel').Text;speed=(Factor-List 'CalculateSpeedFactor')}
}
$chokes=@();$click=Read-Field (Read-Field $widget 'm_chokeButton') 'm_clickableWidget'
foreach($mode in 0..5){foreach($inv in @($false,$true)){foreach($health in 0.,.05,.1,.10000001,.6,1.){
 $clothingInfo.WorldSettings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode)
 Set-Field $clothingPlayer 'm_subsystemPlayerStats' (New-ObjectOf 'Game.SubsystemPlayerStats')
 Set-Property $vitalHealth 'Health' ([single]$health);Set-Property $vitalHealth 'IsInvulnerable' $inv;Set-Property $vitalHealth 'CauseOfDeath' ''
 Set-Property $click 'IsClicked' $true;$widget.Update();Set-Property $click 'IsClicked' $false
 $chokes+=,[ordered]@{mode=$mode;invulnerable=$inv;before=[single]$health;after=$vitalHealth.Health;cause=$vitalHealth.CauseOfDeath;lost=$clothingPlayer.PlayerStats.TotalHealthLost;deaths=$clothingPlayer.PlayerStats.DeathRecords.Count}
}}}
$draws=@();$values=@(0.,1.)
foreach($n in 1..19){$v=[single]($n/20.);$bits=[BitConverter]::SingleToInt32Bits($v);$values+=@([BitConverter]::Int32BitsToSingle($bits-1),$v,[BitConverter]::Int32BitsToSingle($bits+1))}
foreach($name in 'Health','Stamina','Food','Sleep','Temperature','Wetness','Experience'){
 $bar=Read-Field $widget "m_$($name.ToLower())ValueBar"
 foreach($v in $values){$bar.Value=[single]$v;$dc=New-ObjectOf 'Game.Widget+DrawContext';$bar.Draw($dc);$vertices=@();$indices=@()
  foreach($batch in $dc.PrimitivesRenderer2D.TexturedBatches){foreach($vertex in $batch.TriangleVertices){$vertices+=,@($vertex.Position.X,$vertex.Position.Y,$vertex.TexCoord.X,$vertex.TexCoord.Y,[int]$vertex.Color.R,[int]$vertex.Color.G,[int]$vertex.Color.B,[int]$vertex.Color.A)};$indices+=@($batch.TriangleIndices)}
  $draws+=,[ordered]@{name=$name;value=[single]$v;vertices=$vertices;indices=$indices}
 }
}
Write-Host "Executed $($chokes.Count) choke updates and $($draws.Count) bar draws"
# unsupported platform types while VersionsManager enumerates assembly.DefinedTypes prevents the original HelpScreen
# constructor here. Supply its dictionary explicitly using the inspected XML
# normalization, then execute its unchanged GetTopic and the widget link branches.
$help=New-Blank 'Game.HelpScreen';$dictionary=[Activator]::CreateInstance($game.GetType('Game.HelpScreen').GetField('m_topics',$flags).FieldType)
$xml=[System.Xml.Linq.XElement]::Parse([IO.File]::ReadAllText((Join-Path $root 'assets/imported/Help.xml')))
foreach($n in $xml.Elements()){
 $name=[string]$n.Attribute('Name').Value;if(!$name){continue};$text=''
 foreach($line in $n.Value.Split([char]10)){$text+=$line.Trim()+' '};$text=$text.Replace("`r",'').Replace([string][char]0x2019,"'").Replace('\n',"`n")
 $t=New-ObjectOf 'Game.HelpTopic';$t.Name=$name;$t.Title=[string]$n.Attribute('Title').Value;$t.Text=$text;$dictionary[$name]=$t
}
Set-Field $help 'm_topics' $dictionary;$topics=@()
foreach($name in 'Health','Stamina','Hunger','Sleep','Temperature','Wetness','Levels','Clothing'){$topic=$help.GetTopic($name);$topics+=,[ordered]@{name=$topic.Name;title=$topic.Title;text=$topic.Text}}
$engine.GetType('Engine.Dispatcher').GetMethod('Initialize').Invoke($null,@())|Out-Null
$gui=New-ObjectOf 'Game.CanvasWidget';$gui.WidgetsHierarchyInput=$sleepInput;Set-Property $sleepWidget 'GuiWidget' $gui
$game.GetType('Game.ScreensManager').GetField('m_screens',$sf).GetValue($null)['Help']=$help
$dialogType=$game.GetType('Game.DialogsManager');$dialogs=@()
$dialogClothes=@();foreach($slot in 0..3){$dialogClothes+=@($clothing.GetClothes([Enum]::ToObject($slotType,$slot)))}
$dialogContext=[ordered]@{female=([int]$clothingPlayer.PlayerData.PlayerClass-eq1);level=$clothingPlayer.PlayerData.Level;stamina=$vitals.Stamina;mode=[int]$clothingInfo.WorldSettings.GameMode;clothes=$dialogClothes}

foreach($dismiss in 'OK','Cancel'){foreach($name in 'Health','Stamina','Food','Sleep','Temperature','Wetness','Experience','Insulation','Strength','Resilience','Speed','Hunger'){
 $link=Read-Field $widget "m_$($name.ToLower())Link";$clickable=Read-Field $link 'm_clickableWidget';Set-Property $clickable 'IsClicked' $true;$widget.Update();Set-Property $clickable 'IsClicked' $false
 $dialog=$dialogType.GetProperty('Dialogs',$sf).GetValue($null)[0];if(!$dialog){throw "Link did not open original dialog: $name"}
 $vitalEngineTime.GetProperty('FrameDuration',$sf).SetValue($null,[single]1);$dialogType.GetMethod('Update',$sf).Invoke($null,@())|Out-Null
 $game.GetType('Game.Widget').GetMethod('Measure',$flags).Invoke($dialog,@($dialog.Size))|Out-Null
 $game.GetType('Game.Widget').GetMethod('Arrange',$flags).Invoke($dialog,@((Vec2 0 0),$dialog.Size))|Out-Null
 $texts=[ordered]@{}
 if($dialog.GetType().Name-eq'MessageDialog'){
  foreach($key in 'largeLabelWidget','smallLabelWidget','button1Widget','button2Widget'){$texts[$key]=(Read-Field $dialog "m_$key").Text}
  $ok=Read-Field $dialog 'm_button1Widget'
 }else{
  foreach($key in 'titleWidget','descriptionWidget','namesWidget','valuesWidget','totalNameWidget','totalValueWidget'){$texts[$key]=(Read-Field $dialog "m_$key").Text}
  $ok=Read-Field $dialog 'm_okWidget'
 }
 $dialogs+=,[ordered]@{link=$name;dismiss=$dismiss;type=$dialog.GetType().Name;size=@($dialog.Size.X,$dialog.Size.Y);texts=$texts}
 $okClick=Read-Field $ok 'm_clickableWidget';if($dismiss-eq'OK'){Set-Property $okClick 'IsClicked' $true}else{Set-Property $sleepInput 'Cancel' $true};$dialog.Update();Set-Property $okClick 'IsClicked' $false;Set-Property $sleepInput 'Cancel' $false
 if($dialogType.GetProperty('Dialogs',$sf).GetValue($null).Count-ne0){throw "Original OK did not dismiss: $name"}
 $vitalEngineTime.GetProperty('FrameDuration',$sf).SetValue($null,[single]1);$dialogType.GetMethod('Update',$sf).Invoke($null,@())|Out-Null
}}
Write-Host "Executed $($dialogs.Count) original link branches and OK/Cancel dismissals"
$assets=[ordered]@{}
foreach($name in @('Widgets/VitalStatsWidget.xml','Widgets/ClothingWidget.xml','Dialogs/LevelFactorDialog.xml','Dialogs/MessageDialog.xml','Styles/ButtonStyle_70x60.xml','Styles/ButtonStyle_160x60.xml','Help.xml','Atlases/Atlas.txt','Fonts/Pericles18u.bin')){$assets[$name]=(Get-FileHash (Join-Path $root "assets/imported/$name")).Hash.ToLowerInvariant()}
$doc=[ordered]@{format='VITAL-STATS24/1';assemblies=$hashes;assets=$assets;scope='Actual original constructor, Update, Measure/Arrange, complete level factor list getters, health Injure through ChokeButton, HelpScreen.GetTopic with explicit XML-derived dictionary (constructor blocked by UWP VersionsManager), all 12 link Update branches and original OK/Cancel dismissals and value bar draw queues. Real offscreen D3D11 WARP fonts/atlas. Explicit prior component context; not the full source scheduler or framebuffer.';layout=$layout;cases=$cases;garments=$garments;chokes=$chokes;draws=$draws;topics=$topics;dialogs=$dialogs;dialog_context=$dialogContext;help_constructor_executed=$false}
[IO.Directory]::CreateDirectory($OutputDirectory)|Out-Null
$file=Join-Path $OutputDirectory 'reference.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 28 -Compress));$bytes=[IO.File]::ReadAllBytes($file)
$stream=[IO.File]::Create($file+'.gz');$gz=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionLevel]::Optimal);try{$gz.Write($bytes)}finally{$gz.Dispose();$stream.Dispose()}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();cases=$cases.Count;garments=$garments.Count;chokes=$chokes.Count;draws=$draws.Count;topics=$topics.Count;dialogs=$dialogs.Count}) -Depth 8))
$device2.Dispose();$native.Dispose()
