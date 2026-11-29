# Original musket smoke simulation

Direct, unmodified Survivalcraft **2.4.40.8** `GunSmokeParticleSystem`
constructor and `Simulate` execution, exported by
`tools/export_gun_smoke_reference.ps1`. Six controlled cases combine seeds
0, 42 and -9217 with single-precision timesteps 1/30 and 0.1 seconds.
Each case contains 120 frames and all 50 particle slots, including inactive
ones: 720 frames / 36,000 states in total.

Position, velocity, age, lifetime, size, texture slot, flips, pool emission
accumulator, completion and RNG state are captured. Constructor light intensity
is explicitly white; content texture backend is a non-drawing object.
Full scheduler, GPU shading, original framebuffer and audio are outside this gate.

Uncompressed JSON SHA-256:
`a389b676613fcc4fe79c81893ca4102ef6d1921d870573a4e0c7ebc6b8dbea17`.
Independent exports `target/gun-smoke-reference-complete` and
`target/gun-smoke-reference-complete-repeat` have identical raw bytes and manifests.
The source assemblies are recorded in the JSON; executable and Engine hashes
match the frozen weapon-aim24 fixture.

The initial exporter read a protected particle property incorrectly and used a
PowerShell cast literal that produced a null timestep. Its failed test and raw
export remain in `target/gun-smoke-before-particles`. The corrected exporter
rejects invalid timesteps or a particle count other than 50; the Rust comparison
also asserts all 50 slots before comparison to prevent an empty success.
