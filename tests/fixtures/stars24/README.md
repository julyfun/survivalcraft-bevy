# Original star uploads and actual DrawStars execution

`tools/export_stars_reference.ps1` runs the SHA-256-gated original 2.4.40.8
FillStarsBuffers and DrawStars methods unchanged on a real offscreen D3D11 WARP
device. Vertex/index buffers are copied to staging resources and read back;
the managed methods complete normally. No CIL rewriting, patched game methods
or copied generation formulas are used to obtain the original geometry.

The fixed seed 10 generates 250 stars (1,000 vertices / 1,500 indices), including
the three prescribed pole stars, rejection-sampled directions, cubed sizes,
fourth-power byte alpha, tangent frames, UV orientation and winding. DrawStars'
own missing-buffer allocation branch produces identical buffer bytes.

1,056 scenes cover four seasons, eleven clock phases, six precipitation levels
(including 0.89, 0.9 and 0.900001 around the draw threshold), two fog intensities
and two eye heights at large signed coordinates. Original air-fog setup and
CalculateLightIntensity/CalculateSkyFog run normally. Actual draw-call count
changes prove visibility; 351 visible draws expose actual shader alpha and
rotation/translation uniforms. All scenes expose the original depth-read state.
Visible draws use SourceAlpha/One, a clamp/linear Star sampler and alpha > 0.01.

Raw JSON, gzip, manifest and twelve original WARP PNG images independently
repeat byte-for-byte (validation/stars24-integrity.json). Texture SHA-256 is
recorded in the manifest; imported original textures remain untracked.
REA metadata/CIL evidence is validation/stars-rea-evidence.json.

The PNG images are actual original Engine Unlit shader/Star texture rendering
to a black offscreen target, separate from the full game scene. The independent
ray checker uses source buffers and original PNG bilinear sampling. Original
targets use UNorm color; Bevy retains approved linear-color rendering. Separate
native Bevy probes use the production generated mesh, source draw uniforms and
opaque-near / translucent-far controls for depth read and no depth writes.
Normal world captures separately exercise server snapshots and ordinary look
inputs without geometry or uniform injection.

Stars do not advance authoritative RNG or add client-set simulation fields.
The rendering inputs remain authoritative calendar/weather plus replicated eye
position. Lightning/thunder, full enhanced lighting and whole-game parity remain
unfinished; this fixture makes no whole-scene original-device equality claim.
