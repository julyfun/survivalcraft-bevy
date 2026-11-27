# Original rain and snow impact particles

`tools/export_weather_splash_reference.ps1` invokes the original 2.4.40.8
RainSplash/SnowSplash constructors, AddSplash, Simulate and generic particle
Draw methods with controlled textures and camera data. No original method is
patched. Assembly and raw JSON hashes are recorded in manifest.json.

Fourteen traces / 1,260 frames cover water, solids, snow block, air, magma,
slot reuse and pool saturation. All 24,273 retained particle states and 11,776
vertices match src/weather_splash.rs. Another 2,048 probes cover rain and snow
against every 10-bit content ID, including random consumption and inactive slots.
Time-step clamps, random vectors, UV flips, byte colors, lifetimes and original
150-rain/100-snow capacities are included.

Original inactive rain slots can retain a NaN size on unsupported surfaces.
JSON represents this as null; the Rust state preserves it. The Bevy adapter
omits only non-finite submitted quads to protect mesh bounds, with a diagnostic
counter. This is not a change to the captured simulation.

Raw JSON, gzip and manifest match an independent repeat byte-for-byte;
see validation/weathersplash24-integrity.json. These CPU fixtures capture
original queued geometry; native GPU blend/depth checks are separate evidence.
