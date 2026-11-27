# Original sky dome, clouds and celestial batches

`tools/export_sky_reference.ps1` invokes the SHA-256-gated, unmodified original
2.4.40.8 FillSkyVertexBuffer, FillSkyIndexBuffer, DrawClouds and DrawSunAndMoon.
The real sky arrays are captured before deliberately null GPU buffers are used;
cloud/celestial vertices, indices, blend state and depth-write state come from
the actual queued original batches. No game methods are patched. Original
sky/fog, calendar, climate and seeded fog calculations establish dependencies.

352 samples cover four seasons, eleven clock phases, clear/partial/full rain
and dense ground fog, warm low and cold high cameras, large signed world
coordinates and positive/negative cloud clocks. Low cameras face the original
sun/moon orbit using actual Engine matrix operations; high cameras use a fixed
oblique direction. The inputs are recorded, not inferred by the verifier.

45,056 dome vertices, the 714 dome indices and 20,588 cloud/celestial vertices
match Rust exactly, including all positions, UVs, byte colors, indices and
batch states. Engine.Vector2 division's reciprocal multiplication, quadrant
dependent cloud diagonals, mixed f64/f32 UV drift, seasonal orbit matrices,
twilight radii/colors, two additive glows and per-step byte truncation matter.

Raw JSON, gzip and manifest independently repeat byte-for-byte; see
validation/sky24-integrity.json. Assembly and original texture hashes are in
manifest.json. REA metadata/CIL evidence is validation/sky-rea-evidence.json.

Stars, lightning and actual DrawSkydome cache-branch traces are not captured.
Production dome cache thresholds are ported from inspected CIL for the current
zero-lightning case. Native fixed-geometry QA forces refresh; separate world
captures use ordinary authority snapshots and the normal cache.

Native images compare Bevy linear-color rendering, source layer ordering,
depth-read/no-write, premultiplied celestial/cloud blending and additive glows
against independently ray-tested original geometry and original PNG sampling.
They do not claim original device pixels or whole-game parity.
