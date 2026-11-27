# Original air haze and moving height fog

`tools/export_air_fog_reference.ps1` calls the actual, unmodified 2.4.40.8
SubsystemSky.Draw air branch, CalculateFog and CalculateFogNoHaze. Assemblies
are SHA-256 gated by the shared reference setup. Camera, weather, clock and
terrain temperature are controlled; the expected GPU Flush exception occurs
only after the original air parameters and background quad are computed.
No original device image is claimed.

1,440 samples cover four seasons, five clock phases, three signed fog seeds,
four precipitation/fog/progress combinations, three heights/temperatures and
two view directions at visibility 128. All byte colors and scalar parameters
match the Rust implementation exactly. Seven differently oriented probes per
sample compare both haze-inclusive and height-only fog (10,080 point pairs).
Probe Y differs from eye Y to avoid the original CPU's horizontal 0/0.

The formulas retain the seeded layer construction, moving bottom, smoothstep
integral, vertical distance scaling, precipitation haze, dawn/dusk direction,
and truncation of each quarter-color before the four-color sky average. CPU
horizontal 0/0 is retained; the rendering adapter uses its continuous
derivative limit to avoid NaNs. Lightning brightness is not part of this
fixture or the current port.

The renderer applies the fog after enhanced Bevy lighting, in linear color,
per fragment. These are approved presentation adaptations, not a claim of
matching the original vertex fog or device pixels. The current four-chunk
terrain radius uses visibility 64 with the same formulas; this fixture's
captured visibility is 128. Native material probes use the recorded values.

Independent raw JSON, gzip and manifest repeats are checked in
validation/airfog24-integrity.json. Raw hashes are in manifest.json.
