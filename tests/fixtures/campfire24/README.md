# Campfire 2.4.40.8 references

These fixtures execute the installed original assemblies. The exporter checks
`Survivalcraft.exe` SHA-256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
No campfire, terrain, random, weather, mesh or particle method is patched.

- `reference.json(.gz)`: actual `Load`, `AddFuel`, `ResizeCampfire`, `Update`,
  terrain callbacks and chunk discard. 11 scenes, 2473 snapshots and 1024 item
  fuel probes. Covers dry decay, exposed rain/snow, roof protection, ashes,
  fractional fuel, saturation, coolants, explosive priority, support and dictionary order.
- `impacts.json`: 192 actual `OnHitByProjectile` calls, including already removed
  items, Projectile/Pickable, stack counts 1/2/64 and fire data 0/3/15.
- `presentation.json`: actual original model initialization and its 16 meshes,
  collision boxes, emitted light, heat, avoidance and placement return values.
  CPU model buffers retain the imported source vertex/index tags; no GPU allocation.
- `particles.json(.gz)`: 720 actual `FireParticleSystem.Simulate` frames,
  7200 particle states, three sizes, hidden startup, visibility changes and stopping.
  Visibility is explicit previous-draw input; physical GPU output is checked separately.

Audio assertions concern queued names/volume/pitch/time. The probe registers one
named sizzle content tag, so random directory selection is deterministic. It does
not play audio or initialize a graphics device. Support removal uses actual
DestroyCell; the behavior report compares terrain and live fire systems, not its
unrelated debris pool. Original campfire behavior has no Save override. Server
RNG/index/slot persistence is an intentional authoritative-server extension.

Run in PowerShell from the repository root:

```powershell
pwsh -File tools/export_campfire_reference.ps1
pwsh -File tools/export_campfire_presentation_reference.ps1
pwsh -File tools/export_campfire_impacts_reference.ps1
pwsh -File tools/export_campfire_reference.ps1 -OutputDirectory target/campfire-reference-repeat
pwsh -File tools/export_campfire_presentation_reference.ps1 -OutputDirectory target/campfire-reference-repeat
pwsh -File tools/export_campfire_impacts_reference.ps1 -OutputDirectory target/campfire-reference-repeat
python tools/check_campfire_fixtures.py --compare-other target/campfire-reference-repeat
cargo dev -- --verify-campfire
```

All four JSON documents must match independent repeat exports byte for byte.
Manifests and the integrity checker also bind the runtime model/property assets.
