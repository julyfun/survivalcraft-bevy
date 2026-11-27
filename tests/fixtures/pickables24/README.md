# Original pickable oracle

Windows Survivalcraft **2.4.40.8**, executable SHA-256
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
P24/1 reference SHA-256:
`684c451a51342a302ff3d3f899ebbf2816f4f3def375f29192db6c76c97da12f`.

```powershell
pwsh -NoProfile -File tools/export_pickable_reference.ps1
pwsh -NoProfile -File tools/export_pickable_reference.ps1 -OutputDirectory target/pickable-reference-repeat
python tools/check_pickable_fixtures.py --compare-other target/pickable-reference-repeat
cargo dev -- --verify-pickables
cargo test-dev -- --include-ignored
```

The exporter calls the actual original `SubsystemPickables.AddPickable`, `Update`
and protected `Save`, with the original terrain raycasts, fluid sampling,
inventory acquisition and level components. GPU textures are uninitialized CPU
references used by original splash constructors; no particle/audio/explosion
update or rendering is performed. Actor body paths are explicit fixture inputs.
Original simulation methods are not replaced with copied equations.

The primary Update object's `GetHashCode` alone is overridden to return stable
item ID 1, matching the server's deterministic identity-derived fire-check phase.
The original implementation's arbitrary identity hash is not a replayable input.
An initial attempt shifted the shared clock to align fire checks, which also
changed random fluid flow; that attempt was discarded. All final clocks are
unshifted and all reference outputs were regenerated. Spawn RNG samples still
use the actual, original `AddPickable` objects.

47 cases / 3,739 frames cover:

- Air drag, gravity, old-velocity position integration, floor/wall restitution,
  fast tangential impact, bottom/top slabs, stairs, snow and embedded recovery.
- Fixed attraction targets, stuck support/release, frozen unloaded/unfinished
  chunks, and expiry before the chunk-readiness check.
- Wood/stone water density, entry/exit, partial levels, directional flow, magma
  entry versus in-place creation, direct/adjacent fire, and splash creation.
- Category-dependent lifetime, the strict population threshold of 80, painted
  terrain, unripe pumpkins, food and eggs.
- Strict half-second pickup delay, attraction, moving players, dead players,
  full inventories, partial stacks with/without remaining slots, two collectors,
  and experience collection across level boundaries.

160 spawn samples cover four seeds and 32 ordinary / eight experience velocities
per seed, including the original final RNG states. The 1,024-entry runtime
property table is derived from original blocks and category/nutrition queries;
paint and unripe-food masks preserve their effects on lifetime. Assemblies,
BlocksData, slab/stair model payloads and Database are hash-checked.

Rust compares position, velocity, attraction target, count, removal/presence,
stuck transform, splash state, population, acquired counts and level on every
frame. Position/velocity tolerance is `2e-5 m` / `2e-5 m/s`; flags and counts are
exact. Inventory slot outputs are retained, but the current packed 26-slot bag
only compares per-value totals/capacity and level, not original slot layout.
`saved_fields` records actual original Save keys; null means no remaining record.

The game stores only fully built chunks. An unfinished original chunk is
represented as unavailable in the Rust replay. Projectile-hit block behaviors,
explosive responses, full item geometry, full inventory layout, original-save
round trips and full splash/audio reproduction remain outside this acceptance.
