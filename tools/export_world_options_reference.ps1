[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../target/world-options-reference'))
$ErrorActionPreference='Stop'
trap { Write-Host $_.ScriptStackTrace; Write-Host $_.Exception.GetBaseException().ToString(); throw $_ }
. (Join-Path $PSScriptRoot 'export_world_browser_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
$game.GetType('Game.StringsManager').GetMethod('LoadStrings',$sf).Invoke($null,@())|Out-Null
$textureManager=$game.GetType('Game.BlocksTexturesManager')
$textureType=$engine.GetType('Engine.Graphics.Texture2D')
$get=$game.GetType('Game.ContentManager').GetMethods($sf)|Where-Object{$_.Name-eq'Get'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq1}|Select-Object -First 1
$blockTexture=$get.MakeGenericMethod($textureType).Invoke($null,@('Textures/Blocks'))
$textureManager.GetProperty('DefaultBlocksTexture',$sf).SetValue($null,$blockTexture)
$blockType=$game.GetType('Game.Block')
$blocks=[Array]::CreateInstance($blockType,1024)
$data=[IO.File]::ReadAllText((Join-Path $root 'assets/imported/BlocksData.txt'))
foreach($line in ($data.Split("`n")|Select-Object -Skip 1)) {
    $name=$line.Split(';')[0].Trim();if(!$name){continue}
    $type=$game.GetType("Game.$name");if(!$type-or$type.IsAbstract){continue}
    $index=$type.GetField('Index',$sf);if(!$index){continue}
    $id=[int]$index.GetValue($null);$blocks[$id]=[Activator]::CreateInstance($type)
    Set-Field $blocks[$id] 'BlockIndex' $id
}
for($i=0;$i-lt1024;$i++){if(!$blocks[$i]){$blocks[$i]=$blocks[0]}}
$manager=$game.GetType('Game.BlocksManager');$manager.GetField('m_blocks',$sf).SetValue($null,$blocks)
$manager.GetMethod('LoadBlocksData',$sf).Invoke($null,@($data))|Out-Null
$rows=@()
function Option-Bits($settings) {
    return [int][bool]$settings.IsAdventureRespawnAllowed + 2*[int][bool]$settings.AreAdventureSurvivalMechanicsEnabled + 4*[int][bool]$settings.IsFriendlyFireEnabled
}
foreach($existing in @($false,$true)) {
    foreach($mode in 0..5) {
        $actions=if($mode-eq0){@('none','respawn','mechanics','friendly','off')}else{@('none')}
        foreach($action in $actions) {
            $settings=New-ObjectOf 'Game.WorldSettings'
            $settings.Name='Options';$settings.Seed='42'
            $settings.GameMode=[Enum]::ToObject($game.GetType('Game.GameMode'),$mode)
            if($action-eq'off') {
                $settings.IsAdventureRespawnAllowed=$false
                $settings.AreAdventureSurvivalMechanicsEnabled=$false
                $settings.IsFriendlyFireEnabled=$false
            }
            $initial=Option-Bits $settings
            $screen=New-ObjectOf 'Game.WorldOptionsScreen'
            $screen.Enter([object[]]@($settings,$existing))
            $screen.Update()
            $field=@{respawn='m_adventureRespawnButton';mechanics='m_adventureSurvivalMechanicsButton';friendly='m_friendlyFireButton'}[$action]
            if($field) {
                $button=Read-Field $screen $field
                Set-Field (Read-Field $button 'm_clickableWidget') '<IsClicked>k__BackingField' $true
                $screen.Update()
                Set-Field (Read-Field $button 'm_clickableWidget') '<IsClicked>k__BackingField' $false
            }
            $rows+=,[ordered]@{mode=$mode;existing=$existing;initial=$initial;action=$action;flags=(Option-Bits $settings);creative_panel=(Read-Field $screen 'm_creativeModePanel').IsVisible;new_panel=(Read-Field $screen 'm_newWorldOnlyPanel').IsVisible;labels=@((Read-Field $screen 'm_adventureRespawnButton').Text,(Read-Field $screen 'm_adventureSurvivalMechanicsButton').Text,(Read-Field $screen 'm_friendlyFireButton').Text)}
        }
    }
}
$doc=[ordered]@{format='WORLD-OPTIONS24/1';scope='Unmodified original WorldOptionsScreen constructor/Enter/Update, real packed XML and offscreen WARP device; supplied settings and logical click flags only. No physical input, framebuffer or world IO claim.';assembly_sha256=$hashes['Survivalcraft.exe'];cases=$rows}
$path=Join-Path $OutputDirectory 'reference.json'
[IO.File]::WriteAllText($path,($doc|ConvertTo-Json -Depth 8 -Compress)+"`n",[Text.UTF8Encoding]::new($false))
[ordered]@{cases=$rows.Count;sha256=(Get-FileHash $path).Hash.ToLowerInvariant()}|ConvertTo-Json
