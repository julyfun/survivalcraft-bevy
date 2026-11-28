[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory,[switch]$SetupOnly)
$browserSetupOnly=$SetupOnly;$ErrorActionPreference='Stop'
if(!$OutputDirectory){$OutputDirectory=Join-Path $PSScriptRoot '../target/world-browser-reference'}
trap { Write-Host $_.ScriptStackTrace;Write-Host $_.Exception.GetBaseException().ToString();throw $_ }
. (Join-Path $PSScriptRoot 'reference_world_browser_bootstrap.ps1')
# A real offscreen WARP device loads the unchanged original widget content.
$dx=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'SharpDX.dll'))
$dx11=[Reflection.Assembly]::LoadFrom((Join-Path $runtime 'SharpDX.Direct3D11.dll'))
$deviceType=$dx11.GetType('SharpDX.Direct3D11.Device');$driver=$dx.GetType('SharpDX.Direct3D.DriverType')
if(!$driver){$driver=$dx11.GetType('SharpDX.Direct3D.DriverType')}
$native=$deviceType.GetConstructor([type[]]@($driver)).Invoke(@([Enum]::Parse($driver,'Warp')))
$query=$deviceType.GetMethods()|Where-Object{$_.Name-eq'QueryInterface'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq0}|Select-Object -First 1
$device2=$query.MakeGenericMethod($dx11.GetType('SharpDX.Direct3D11.Device2')).Invoke($native,@())
$wrapper=$engine.GetType('Engine.Graphics.Wrapper');$wrapper.GetField('Device',$sf).SetValue($null,$device2);$wrapper.GetField('Context',$sf).SetValue($null,$device2.ImmediateContext2)
$fontMap=@{}
foreach($size in 12,18,24,32){
 $stream=[IO.File]::OpenRead((Join-Path $root "assets/imported/Fonts/Pericles$size.bin"))
 try{$font=$engine.GetType('Engine.Content.BitmapFontContentReader').GetMethod('ReadBitmapFont').Invoke($null,@($stream))}finally{$stream.Dispose()}
 $engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@("Fonts/Pericles$size",$font))|Out-Null;$fontMap[$size]=$font
}
$engine.GetType('Engine.Media.BitmapFont').GetField('m_debugFont',$sf).SetValue($null,$fontMap[24])
$game.GetType('Game.TextureAtlasManager').GetMethod('LoadAtlases',$sf).Invoke($null,@())|Out-Null
if($browserSetupOnly){return}
$game.GetType('Game.StringsManager').GetMethod('LoadStrings',$sf).Invoke($null,@())|Out-Null
$screens=$game.GetType('Game.ScreensManager')
$screens.GetField('<PreviousScreen>k__BackingField',$sf).SetValue($null,(New-Blank 'Game.MainMenuScreen'))
$modeType=$game.GetType('Game.GameMode');$settingsType=$game.GetType('Game.WorldSettings')
$vdType=$entities.GetType('TemplatesDatabase.ValuesDictionary')
function World-Map($v){
 $r=[ordered]@{}
 foreach($key in $v.Keys){$value=$v[$key]
  if($value-is[Enum]){$value=[int]$value}
  elseif($value-is$vdType){$value=World-Map $value}
  elseif($value.GetType().FullName-eq'Engine.Vector2'){$value=@($value.X,$value.Y)}
  $r[[string]$key]=$value
 }
 return $r
}
function World-Data($s,[bool]$liveOnly=$false){$v=[Activator]::CreateInstance($vdType);$s.Save($v,$liveOnly);return World-Map $v}
function Text-Units([string]$text){return ,@($text.ToCharArray()|ForEach-Object{[int]$_})}
$allowed=$game.GetType('Game.SelectGameModeDialog').GetMethod('GetAllowedGameModes',$sf)
$newModes=@($allowed.Invoke($null,@($false))|ForEach-Object{[int]$_})
$editModes=@($allowed.Invoke($null,@($true))|ForEach-Object{[int]$_})
$modeNames=@([Enum]::GetValues($modeType)|ForEach-Object{$_.ToString()})
$starts=@([Enum]::GetValues($game.GetType('Game.StartingPositionMode'))|ForEach-Object{$_.ToString()})
$names=[IO.File]::ReadAllText((Join-Path $root 'assets/imported/NewWorldNames.txt')).Split([char[]]@([char]10,[char]13),[StringSplitOptions]::RemoveEmptyEntries)
$readOnlyNames=[Activator]::CreateInstance($engine.GetType('Engine.ReadOnlyList`1').MakeGenericType([string]),[object[]]@(,$names))
$game.GetType('Game.WorldsManager').GetField('m_newWorldNames',$sf).SetValue($null,$readOnlyNames)
$defaults=World-Data (New-ObjectOf 'Game.WorldSettings')
$factory=New-ObjectOf 'Game.NewWorldScreen';$random=[Activator]::CreateInstance($game.GetType('Game.Random'),@([int]42));Set-Field $factory 'm_random' $random
$generated=[Collections.Generic.List[object]]::new()
foreach($i in 0..63){$before=$random.State;$factory.Enter([object[]]@());$generated.Add([ordered]@{before=$before;after=$random.State;settings=(World-Data (Read-Field $factory 'm_worldSettings'))})}
$returns=[Collections.Generic.List[object]]::new()
$same=Read-Field $factory 'm_worldSettings';$same.Name='Draft kept';$same.Seed='keep seed';$same.GameMode=[Enum]::ToObject($modeType,0)
foreach($optionsReturn in @($true,$false)){
 $previous=if($optionsReturn){New-Blank 'Game.WorldOptionsScreen'}else{New-Blank 'Game.MainMenuScreen'}
 $screens.GetField('<PreviousScreen>k__BackingField',$sf).SetValue($null,$previous)
 $before=$random.State;$factory.Enter([object[]]@());$after=Read-Field $factory 'm_worldSettings'
 $returns.Add([ordered]@{from_options=$optionsReturn;before=$before;after=$random.State;same_settings=[object]::ReferenceEquals($same,$after);settings=(World-Data $after)})
}
$screens.GetField('<PreviousScreen>k__BackingField',$sf).SetValue($null,(New-Blank 'Game.MainMenuScreen'))
$starting=[Collections.Generic.List[object]]::new()
$startScreen=New-ObjectOf 'Game.NewWorldScreen';$startSettings=New-ObjectOf 'Game.WorldSettings';$startSettings.Name='Start';Set-Field $startScreen 'm_worldSettings' $startSettings
$clickable=Read-Field (Read-Field $startScreen 'm_startingPositionButton') 'm_clickableWidget'
foreach($i in 0..11){Set-Field $clickable '<IsClicked>k__BackingField' $true;$startScreen.Update();Set-Field $clickable '<IsClicked>k__BackingField' $false;$starting.Add([ordered]@{mode=[int]$startSettings.StartingPositionMode;label=(Read-Field $startScreen 'm_startingPositionButton').Text})}
$cn=[string]([char]0x4e2d)+([char]0x6587);$emoji=[char]::ConvertFromUtf32(0x1f600)
$inputs=@('','A','1','World 42','abcdefghijklmn','abcdefghijklmno',' a','a ','a-b',$cn,('a'+[char]0x4e2d+'b'),"a`tb",$emoji,([string][char]0xe9),'A  B',('ABCDEFGHIJKLM'+$emoji))
$seeds=@('','0','42','-1','hello',$cn,($emoji*8),('ABCDEFGHIJKLM'+$emoji),"A`r`nB",'abcdefghijklmnop')
$newCases=[Collections.Generic.List[object]]::new()
for($i=0;$i-lt($inputs.Count+$seeds.Count);$i++){foreach($mode in $newModes){foreach($focus in @($false,$true)){
 $name=if($i-lt$inputs.Count){$inputs[$i]}else{'World 42'}
 $seed=if($i-lt$inputs.Count){$seeds[$i%$seeds.Count]}else{$seeds[$i-$inputs.Count]}
 $screen=New-ObjectOf 'Game.NewWorldScreen';$s=New-ObjectOf 'Game.WorldSettings';$s.Name='Initial';Set-Field $screen 'm_worldSettings' $s
 $screen.Update()
 $nameBox=Read-Field $screen 'm_nameTextBox';$seedBox=Read-Field $screen 'm_seedTextBox'
 $nameBox.Text=$name;$seedBox.Text=$seed;Set-Field $seedBox 'm_hasFocus' $focus
 $screen.GetType().GetMethod('<Update>b__13_0',$flags).Invoke($screen,@([Enum]::ToObject($modeType,$mode)))|Out-Null
 $screen.Update()
 $newCases.Add([ordered]@{name_input=(Text-Units $name);seed_input=(Text-Units $seed);mode=$mode;focused=$focus;name=(Text-Units $s.Name);seed=(Text-Units $s.Seed);name_maximum=$nameBox.MaximumLength;seed_maximum=$seedBox.MaximumLength;play_visible=(Read-Field $screen 'm_playButton').IsVisible;error_visible=(Read-Field $screen 'm_errorLabel').IsVisible;blank_seed_visible=(Read-Field $screen 'm_blankSeedLabel').IsVisible;mode_label=(Read-Field $screen 'm_gameModeButton').Text;starting_label=(Read-Field $screen 'm_startingPositionButton').Text;description=(Read-Field $screen 'm_descriptionLabel').Text})
}}}
$modifyCases=[Collections.Generic.List[object]]::new()
foreach($originalMode in $editModes){foreach($desiredMode in $editModes){foreach($name in @('World 42','Renamed','','Bad-Name','abcdefghijklmno')){
 $s=New-ObjectOf 'Game.WorldSettings';$s.Name='World 42';$s.Seed='Original seed';$s.GameMode=[Enum]::ToObject($modeType,$originalMode)
 $screen=New-ObjectOf 'Game.ModifyWorldScreen';$screen.Enter([object[]]@('data:/unopened-private-scene',$s))
 $screen.Update()
 if((Read-Field $screen 'm_changingGameModeAllowed')){$screen.GetType().GetMethod('<Update>b__17_0',$flags).Invoke($screen,@([Enum]::ToObject($modeType,$desiredMode)))|Out-Null}
 (Read-Field $screen 'm_nameTextBox').Text=$name;$screen.Update()
 $modifyCases.Add([ordered]@{original_mode=$originalMode;requested_mode=$desiredMode;name_input=(Text-Units $name);name=(Text-Units $s.Name);mode=[int]$s.GameMode;mode_enabled=(Read-Field $screen 'm_gameModeButton').IsEnabled;apply_enabled=(Read-Field $screen 'm_applyButton').IsEnabled;upload_enabled=(Read-Field $screen 'm_uploadButton').IsEnabled;error_visible=(Read-Field $screen 'm_errorLabel').IsVisible;description_visible=(Read-Field $screen 'm_descriptionLabel').IsVisible;seed_label=(Read-Field $screen 'm_seedLabel').Text})
}}}
$resets=[Collections.Generic.List[object]]::new()
foreach($mode in $editModes){foreach($terrain in 0..3){foreach($hasOriginal in @($false,$true)){
 $s=New-ObjectOf 'Game.WorldSettings';$s.Name='Reset';$s.Seed='Persistent';$s.GameMode=[Enum]::ToObject($modeType,$mode);$s.TerrainGenerationMode=[Enum]::ToObject($game.GetType('Game.TerrainGenerationMode'),$terrain)
 $s.EnvironmentBehaviorMode=[Enum]::ToObject($game.GetType('Game.EnvironmentBehaviorMode'),1);$s.TimeOfDayMode=[Enum]::ToObject($game.GetType('Game.TimeOfDayMode'),4)
 $s.AreWeatherEffectsEnabled=$false;$s.IsAdventureRespawnAllowed=$false;$s.AreAdventureSurvivalMechanicsEnabled=$false;$s.IsFriendlyFireEnabled=$false;$s.AreSupernaturalCreaturesEnabled=$false
 $s.TerrainLevel=128;$s.ShoreRoughness=[single]0.9;$s.TerrainBlockIndex=92;$s.TerrainOceanBlockIndex=92;$s.TemperatureOffset=[single]4;$s.HumidityOffset=[single]-6;$s.SeaLevelOffset=7;$s.BiomeSize=[single]2
 $s.AreSeasonsChanging=$false;$s.YearDays=[single]1;$s.TimeOfYear=[single]0.8
 $original=if($hasOriginal){$o=New-ObjectOf 'Game.WorldSettings';$o.AreSeasonsChanging=$true;$o.YearDays=[single]12;$o.TimeOfYear=[single]0.33;$o}else{$null}
 $before=World-Data $s;$s.ResetOptionsForNonCreativeMode($original)
 $resets.Add([ordered]@{before=$before;original=$(if($original){World-Data $original}else{$null});after=(World-Data $s)})
}}}
$fieldCases=[Collections.Generic.List[object]]::new()
foreach($field in $settingsType.GetFields($flags)){
 if($field.IsStatic){continue}
 $s=New-ObjectOf 'Game.WorldSettings';$s.Name='World 42'
 $a=[Activator]::CreateInstance($vdType);$s.Save($a,$true)
 if($field.FieldType-eq[string]){$field.SetValue($s,'Changed')}
 elseif($field.FieldType-eq[bool]){$field.SetValue($s,!$field.GetValue($s))}
 elseif($field.FieldType.IsEnum){$values=[Enum]::GetValues($field.FieldType);$field.SetValue($s,$values[($values.IndexOf($field.GetValue($s))+1)%$values.Length])}
 elseif($field.FieldType-eq[int]){$field.SetValue($s,[int]($field.GetValue($s)+1))}
 elseif($field.FieldType-eq[single]){$field.SetValue($s,[single]($field.GetValue($s)+0.25))}
 elseif($field.FieldType.FullName-eq'Engine.Vector2'){$field.SetValue($s,(Vec2 500 600))}
 elseif($field.Name-eq'Palette'){$s.Palette.Names[0]='Changed color'}
 else{throw "Uncaptured original settings field $($field.Name)"}
 $b=[Activator]::CreateInstance($vdType);$s.Save($b,$true)
 $equal=$game.GetType('Game.ModifyWorldScreen').GetMethod('CompareValueDictionaries',$sf).Invoke($null,@($a,$b))
 $fieldCases.Add([ordered]@{field=$field.Name;live_changed=(!$equal);saved_full=(World-Data $s);saved_live=(World-Data $s $true)})
}
$settings=New-ObjectOf 'Game.WorldSettings';$settings.Name='World 42'
$full=World-Data $settings;$live=World-Data $settings $true
# A real Setup Players click reaches original CreateWorld. UWP storage rejects
# this unpackaged process before any file creation; the source UI reset prefix
# is still observed. The only supplied storage root resolves inside target/.
$manager=$game.GetType('Game.WorldsManager');$rootField=$manager.GetField('WorldsDirectoryName',$sf);$oldRoot=$rootField.GetValue($null)
$private=[IO.Path]::GetFullPath((Join-Path $root 'target/world-browser-original-prefix'))
$targetRoot=[IO.Path]::GetFullPath((Join-Path $root 'target'))+'\'
if(!$private.StartsWith($targetRoot,[StringComparison]::OrdinalIgnoreCase)){throw 'Source IO probe must remain inside target/'}
$uri='data:'+$private;$resolved=$engine.GetType('Engine.Storage').GetMethod('GetSystemPath').Invoke($null,@($uri))
if([IO.Path]::GetFullPath($resolved)-cne$private){throw 'Original storage resolved outside private directory'}
$rootField.SetValue($null,$uri);$playClicks=[Collections.Generic.List[object]]::new()
try{foreach($mode in $newModes){
 $s=New-ObjectOf 'Game.WorldSettings';$s.Name='Play prefix';$s.Seed='42';$s.GameMode=[Enum]::ToObject($modeType,$mode)
 $s.TerrainGenerationMode=[Enum]::ToObject($game.GetType('Game.TerrainGenerationMode'),2);$s.AreWeatherEffectsEnabled=$false;$s.IsAdventureRespawnAllowed=$false;$s.AreAdventureSurvivalMechanicsEnabled=$false
 $screen=New-ObjectOf 'Game.NewWorldScreen';Set-Field $screen 'm_worldSettings' $s;$screen.Update();$before=World-Data $s
 Set-Field (Read-Field (Read-Field $screen 'm_playButton') 'm_clickableWidget') '<IsClicked>k__BackingField' $true
 $errorType=$null;$hresult=0
 try{$screen.Update()}catch{$errorType=$_.Exception.GetBaseException().GetType().FullName;$hresult=$_.Exception.GetBaseException().HResult}
 if($hresult-ne-2147009196){throw "Unexpected source CreateWorld result: $errorType / $hresult"}
 $playClicks.Add([ordered]@{mode=$mode;before=$before;after=(World-Data $s);create_error=$errorType;hresult=$hresult;private_directory_created=[IO.Directory]::Exists($private)})
}}finally{$rootField.SetValue($null,$oldRoot)}
$doc=[ordered]@{format='WORLD-BROWSER24/1';assemblies=$hashes;scope='Actual original NewWorldScreen/ModifyWorldScreen constructors, TextBox setters/callbacks, Update/Enter, SelectGameModeDialog mode order, WorldSettings Save/Reset and recursive dirty comparison. Windows PowerShell/.NET Framework supports original WinRT metadata. Offscreen D3D WARP with real fonts/atlas and actual packed-content XML readers, controlled focus/previous screen/RNG and logical click flags. Five Setup Players clicks execute the reset prefix and reach CreateWorld but fail with no-package-identity at private-directory creation, before seed conversion or file writes. No physical input, successful source creation/roundtrip or source framebuffer claim.';new_modes=$newModes;edit_modes=$editModes;mode_names=$modeNames;starting_modes=$starts;default_settings=$defaults;new_world_names_sha256=(Get-FileHash (Join-Path $root 'assets/imported/NewWorldNames.txt')).Hash.ToLowerInvariant();new_world_names_count=$names.Count;generated_names=$generated;options_returns=$returns;starting_clicks=$starting;new_cases=$newCases;modify_cases=$modifyCases;resets=$resets;field_cases=$fieldCases;play_clicks=$playClicks;full_save_fields=@($full.Keys);live_save_fields=@($live.Keys)}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'reference.json'),($doc|ConvertTo-Json -Depth 30 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
Write-Host "Captured $($newCases.Count) new-world / $($modifyCases.Count) modify frames, $($resets.Count) resets, $($fieldCases.Count) field probes and $($generated.Count) Enter calls"
