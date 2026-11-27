# Original rain and snow shafts

`tools/export_precipitation_reference.ps1` constructs actual original
PrecipitationShaftParticleSystem instances and invokes unmodified Simulate,
RaycastParticle and Draw. Real clock/camera/terrain dependencies and seeded
randomness cover rain, snow, water, roof, vertical camera movement, turn-away,
type changes and fade-out. Four further thin-thermometer cases exercise top-face
transparency of upper/lower slabs and stairs below the thin block.

12 cases / 2,880 frames / 19,624 queued vertices match exactly, including all
four particle slots, retained fields, RNG state, emission accumulator, visibility,
cached environment, collision limit, UVs, byte color and triangle/quad positions.
Raw JSON, gzip and manifest independently repeat byte-for-byte.

The original top-face distinction first failed in Rust, then passed after the
fix. Evidence: validation/precipitation-thin-shape-regression.json. The original
secondary splash dependencies are instantiated, but their lifetime/rendering is
not captured here. Texture objects stand in for the GPU resource; CPU geometry
capture does not claim original device pixels. Native Bevy captures load the
actual imported RainParticle/SnowParticle PNG assets.
