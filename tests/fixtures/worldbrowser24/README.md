# Original world menu and settings policies

Unmodified Survivalcraft 2.4.40.8, executable SHA-256
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
The export records all loaded assembly hashes. Run the exporter with Windows
PowerShell 5.1 / .NET Framework, which supports the original WinRT metadata:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/export_world_browser_reference.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tools/export_world_browser_reference.ps1 -OutputDirectory target/world-browser-reference-repeat
```

The original NewWorldScreen and ModifyWorldScreen constructors load the actual
packed XML and styles, original atlas and fonts using a real offscreen D3D11
WARP device. Content methods, screen methods and callbacks are unchanged.
The helper registers exact loaded assemblies/converters for desktop discovery,
caches real decoded fonts and supplies the original NewWorldNames list. There
is no window, OS input, original game framebuffer or physical click claim.

The corpus executes 260 NewWorldScreen.Update and 180 ModifyWorldScreen.Update
frames after an initial populated frame. Text is set through the real
TextBoxWidget setters and original TextChanged callbacks. Focus and previous
screen are explicit context inputs. The input limit is fourteen UTF-16 units,
including the original possibility of splitting a surrogate pair; input and
result are recorded as unit arrays without replacing invalid Unicode.

Actual SelectGameModeDialog.GetAllowedGameModes returns new-world order
Creative, Survival, Challenging, Harmless, Cruel; editing also includes Adventure.
Cruel worlds disable changing their mode. Apply requires a valid changed draft;
Upload requires a valid unchanged draft. The source's live-only Save and actual
recursive dictionary comparer are exercised by 27 individual field changes:
fifteen keys are live-editable; seed, starting position and generation settings
are excluded. Palette, texture and original serialization version are included.
This is a settings contract, not a functioning upload implementation.

Sixty-four actual Enter calls use controlled Random seed 42 and the 1,487 real
world names; state and defaults are captured each time. Two more Enter calls
verify that returning from Options keeps the draft/RNG while entering from the
main menu replaces it. Twelve actual starting-position click flags cycle
Easy/Medium/Hard. Forty-eight actual ResetOptionsForNonCreativeMode calls
cover four terrain types, all six mode values and optional original seasons.

Five actual Setup Players click flags execute the source reset prefix and enter
WorldsManager.CreateWorld. The only supplied storage root resolves inside the
workspace's target directory. The unpackaged probe then receives the original
no-package-identity error (HRESULT 0x80073D54) during directory creation, before
seed conversion or file writes. No directory is created. This is explicitly
**not** successful original world creation, seed conversion execution, file IO
parity, save roundtrip, or a package-identity workaround. The static seed
algorithm and directory naming remain readable in REA's original CIL.

The .NET Core attempt cannot enumerate the original WinRT types; switching to
.NET Framework made original screen construction, version initialization and
the methods above executable. It did not grant the process package identity.
No original DLL or method was patched. REA's unmodified managed inspector
provides 193 complete method anchors across the game and Engine.Storage.

The Rust model is currently **cfg(test)**. It has typed world settings, raw
UTF-16 form state, source resets, dirty-field comparison and semantic button
states without Bevy UI, devices or filesystem dependencies. The live game
launcher and menus have not yet been changed. Native world-browser operation,
authoritative create/load/change, safe old-host shutdown and replica cleanup
must be implemented and verified separately. JSON serialization rejects an
invalid UTF-16 field instead of silently saving a different seed/name; this
boundary rule is not claimed as an executed original JSON serializer.
