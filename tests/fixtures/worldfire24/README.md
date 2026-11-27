# World fire effects 2.4.40.8

These records run installed original methods without patching their implementations.
The executable hash is `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

- `furnace.json(.gz)`: six actual furnace lifecycle calls (64/65 transitions avoid
  the unrelated block-entity factory), 20 actual FireParticleSystem.Draw queries
  using CPU batches without flushing a GPU, 240 Simulate frames / 2400 particle states.
  Captures original `.15` size, `(x+.5,y+.2,z+.5)` origin, 16m visibility,
  orientation modification retaining the same pool, immediate removal and discard.
- `sound.json(.gz)`: 720 actual FireBlockBehavior.Update frames with listener movement,
  dictionary slot reuse, removal during a copied scan and the 50-cell cap. Original
  long-burning fuel 150 avoids unrelated burns. Also 240 real AmbientSounds.Update
  frames, including volume saturation and the strict pause threshold. Original Sound
  objects have a null native voice and an initialized lock; Volume/Play/Pause execute
  unchanged, with no audio I/O. SharpDX dependency hashes are recorded.
- `debris.json(.gz)`: actual BurntDebris constructor and 1000 Simulate frames /
  15000 particle states. Random's default counter is set to 42 immediately before
  construction. Real lighting tables at brightness .5 and real terrain rays cover
  floors, walls, corners, leaves, slabs, an inside start, negative chunks and y=255.
  Checks each byte of RGBA fade, lifetimes, slots and velocities, including dt clamp.
- `budget.json`: actual QueueBurnAway/Update, nearest view queries and debris
  constructors for two successive batches at four listener positions. Checks
  strict 24m / cap 15 debris and strict 16m / cap 4 sizzles.

Every JSON has a recorded SHA-256 and an independent process repeat. JSON/GZip
equality and branch coverage are checked by `check_world_fire_fixtures.py`.

```powershell
pwsh -File tools/export_world_fire_effects_reference.ps1
pwsh -File tools/export_burnt_debris_reference.ps1
pwsh -File tools/export_fire_budget_reference.ps1
pwsh -File tools/export_world_fire_effects_reference.ps1 -OutputDirectory target/worldfire-reference-repeat
pwsh -File tools/export_burnt_debris_reference.ps1 -OutputDirectory target/worldfire-reference-repeat
pwsh -File tools/export_fire_budget_reference.ps1 -OutputDirectory target/worldfire-reference-repeat
python tools/check_world_fire_fixtures.py --compare-other target/worldfire-reference-repeat
cargo dev -- --verify-world-fire-effects
```

The byte-level kernel evidence is conditional on supplied world/listener state.
It does not prove an entire rendered frame or physical speaker output identical.
Production burnt debris keeps the original byte fade but uses approved Bevy PBR
lighting while original terrain-light propagation is still being implemented.
