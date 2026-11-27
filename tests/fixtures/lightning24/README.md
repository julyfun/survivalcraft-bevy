# Original lightning reference

Captured from the unchanged Windows Survivalcraft 2.4.40.8 assemblies. Hashes
are recorded in `manifest.json`; imported executables and assets are not included.

```powershell
pwsh -NoProfile -File tools/export_lightning_reference.ps1
pwsh -NoProfile -File tools/export_lightning_draw_reference.ps1
cargo dev -- --verify-lightning
```

`reference.json(.gz)` records 44 actual `MakeLightningStrike` calls, 441 body
checks in 40 accepted strikes, queued thunder and explosions, debris construction,
and 19,036 actual `UpdateLightning` sampling passes. Cases cover listener height
and strict distances, cooldown, active strikes, static worlds, five sampled leaf
classes, manual leaf bypass, exact body gates, broad-phase statistics, missing
OnFire components, body registration order, invalid chunks, partial rain, zero
and autumn-first-storm intensity, busy skies and the one-second event phase.

`draw.json(.gz)` records six completed original `DrawLightning` calls: 13,590
managed line vertices/indices, actual Gaussian jitter, byte colors, depth/blend
state, post-draw decay and RNG state. It also records 72 original sky colors
with lightning brightness, including horizon and overhead directions. These
are managed draw buffers, not original GPU pixel captures. The original seed-zero
Gaussian edge case produces NaNs; the fixture retains them as JSON strings and
the checker compares their nonfinite classification. Other coordinates compare
as exact f32 values. The reference CLR saturates the original float-to-uint
conversion at negative coordinates; wrapping that conversion changes the bolt.

The exporters construct controlled terrain, clocks, entities, listeners and
camera/fog parameters. Field-store delegates avoid initializing unused GPU
resources. They never replace game methods or rewrite CIL. Thunder is queued
through the actual audio subsystem using one registered content tag per sound
directory; this export does not play device audio. Debris construction is checked
at 125 particles. Generic client simulation/rendering is now covered separately
by `../blockdebris24/`; that fixture also adds the omitted Mimosa leaf (256) and
checks all six registered leaf subclasses with the actual strike method.

All five generated JSON, gzip and manifest files were independently regenerated
and compared byte for byte. Renderer probes and real local/TCP server acceptance
are reported separately under `validation/`.
