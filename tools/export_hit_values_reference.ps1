[CmdletBinding()]
param([string]$PackageDirectory,[string]$OutputDirectory=(Join-Path $PSScriptRoot '../tests/fixtures/combat24'))
$ErrorActionPreference='Stop'
trap{Write-Host $_.ScriptStackTrace;throw}
. (Join-Path $PSScriptRoot 'export_footsteps_reference.ps1') -PackageDirectory $PackageDirectory -OutputDirectory $OutputDirectory -SetupOnly
. (Join-Path $PSScriptRoot 'reference_items.ps1');Initialize-ReferenceItems
# A real offscreen D3D11 WARP device loads the unchanged original font and shader.
$dx=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.dll'));$dx11=[Reflection.Assembly]::LoadFrom((Join-Path $root 'target/reference-runtime/SharpDX.Direct3D11.dll'))
$deviceType=$dx11.GetType('SharpDX.Direct3D11.Device');$driver=$dx.GetType('SharpDX.Direct3D.DriverType');if(!$driver){$driver=$dx11.GetType('SharpDX.Direct3D.DriverType')}
$native=$deviceType.GetConstructor([type[]]@($driver)).Invoke(@([Enum]::Parse($driver,'Warp')))
$query=$deviceType.GetMethods()|Where-Object{$_.Name-eq'QueryInterface'-and$_.IsGenericMethodDefinition-and$_.GetParameters().Count-eq0}|Select-Object -First 1
$device2=$query.MakeGenericMethod($dx11.GetType('SharpDX.Direct3D11.Device2')).Invoke($native,@());$wrapper=$engine.GetType('Engine.Graphics.Wrapper');$wrapper.GetField('Device',$sf).SetValue($null,$device2);$wrapper.GetField('Context',$sf).SetValue($null,$device2.ImmediateContext2)
$stream=[IO.File]::OpenRead((Join-Path $root 'assets/imported/Fonts/Pericles18.bin'))
try{$font=$engine.GetType('Engine.Content.BitmapFontContentReader').GetMethod('ReadBitmapFont').Invoke($null,@($stream))}finally{$stream.Dispose()}
$engine.GetType('Engine.Content.ContentCache').GetMethod('Set').Invoke($null,@('Fonts/Pericles18',$font))|Out-Null
$fontType=$font.GetType();$fontType.GetField('m_debugFont',$sf).SetValue($null,$font);$glyphs=@()
foreach($code in @(' ','-','0','1','2','3','4','5','6','7','8','9','M','i','s')){$g=$font.GetGlyph([char]$code);$glyphs+=,[ordered]@{code=$code;uv1=@($g.TexCoord1.X,$g.TexCoord1.Y);uv2=@($g.TexCoord2.X,$g.TexCoord2.Y);offset=@($g.Offset.X,$g.Offset.Y);width=$g.Width;blank=$g.IsBlank}}
$fontData=[ordered]@{width=$font.Texture.Width;height=$font.Texture.Height;glyph_height=$font.GlyphHeight;spacing=@($font.Spacing.X,$font.Spacing.Y);scale=$font.Scale;glyphs=$glyphs}
$traces=@()
foreach($case in @(@{name='damage';text='-6';dt=([single](1./30.));camera=@(.5,66,5)},@{name='miss';text='Miss';dt=.05;camera=@(4,67,6)},@{name='long-number';text='-123';dt=.2;camera=@(.5,66,15)},@{name='zero-delta';text='-1';dt=0;camera=@(.5,66,5)},@{name='negative-delta';text='-2';dt=-1;camera=@(.5,66,5)},@{name='too-near';text='-3';dt=.01;camera=@(.5,66,.6)},@{name='too-far';text='-4';dt=.01;camera=@(.5,66,25)})){
 $game.GetType('Game.Random').GetField('m_counter',$sf).SetValue($null,[int]123)
 $white=[Activator]::CreateInstance($engine.GetType('Engine.Color'),@(255,255,255,255));$pool=[Activator]::CreateInstance($game.GetType('Game.HitValueParticleSystem'),@((Vec3 .5 66 .5),(Vec3 0 0 -1),$white,[string]$case.text))
 $parts=New-ObjectOf 'Game.SubsystemParticles';$parts.AddParticleSystem($pool);$camera=New-Blank 'Game.FppCamera';Set-Field $camera 'm_viewPosition' (Vec3 $case.camera[0] $case.camera[1] $case.camera[2]);Set-Field $camera 'm_viewDirection' (Vec3 0 0 -1)
 $frames=@();for($i=0;$i-lt40;$i++){
  $dt=[single]$(if($i-eq0){0}else{$case.dt});$ended=$pool.Simulate($dt);$batch=Read-Field $pool 'm_batch';if($batch){$batch.TriangleVertices.Clear();$batch.TriangleIndices.Clear()}
  $pool.Draw($camera);$batch=Read-Field $pool 'm_batch';$vertices=@();foreach($v in $batch.TriangleVertices){$vertices+=,[ordered]@{p=(V $v.Position);uv=@($v.TexCoord.X,$v.TexCoord.Y);color=@([int]$v.Color.R,[int]$v.Color.G,[int]$v.Color.B,[int]$v.Color.A)}}
  $p=(Read-Field $pool 'm_particles')[0];$frames+=,[ordered]@{dt=$dt;ended=$ended;active=$p.IsActive;ttl=$p.TimeToLive;position=(V $p.Position);velocity=(V $p.Velocity);color=@([int]$p.Color.R,[int]$p.Color.G,[int]$p.Color.B,[int]$p.Color.A);vertices=$vertices;indices=@($batch.TriangleIndices)}
 }
 $ordered=[ordered]@{};foreach($key in ($case.Keys|Sort-Object)){$ordered[$key]=$case[$key]};$traces+=,[ordered]@{case=$ordered;frames=$frames};Write-Host "Executed original floating values $($case.name)"
}
$doc=[ordered]@{format='HIT-VALUES24/1';assemblies=$hashes;scope='Actual unmodified HitValueParticleSystem constructor/Simulate/Draw and original Pericles18 font/FontBatch3D.QueueText on a real offscreen D3D11 WARP device. Captures CPU draw queues and indices, not a framebuffer comparison. Declared constructor RNG counter, positions, camera and dt.';font=$fontData;traces=$traces}
$file=Join-Path $OutputDirectory 'hit-values.json';[IO.File]::WriteAllText($file,(ConvertTo-Json -InputObject $doc -Depth 24 -Compress));[IO.File]::WriteAllText((Join-Path $OutputDirectory 'hit-values-manifest.json'),(ConvertTo-Json -InputObject ([ordered]@{sha256=(Get-FileHash $file).Hash.ToLowerInvariant();traces=$traces.Count;frames=280;vertices=($traces.frames.vertices.Count|Measure-Object -Sum).Sum}) -Depth 8))
$device2.Dispose();$native.Dispose()
