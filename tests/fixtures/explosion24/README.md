# Original explosion and block-drop evidence

All probes execute the unmodified Windows Store 2.4.40.8 assemblies. Their SHA-256
and the imported BlocksData.txt hash are recorded in the manifests. No explosion,
drop, health, impulse or item method is replaced by copied equations.

* `reference.json.gz` (`EX24/1`): 42 scenes, 41,957 pressure cells, 1,826 terrain
  changes, 1,429 generated projectiles, 840 impulse/damage samples, ordered static
  postprocessing, 20,854 particle strengths from unexhausted pools, 33 initial fire
  cells, queued audio, explosion RNG and every block's final drop RNG.
* `dynamics.json.gz` (`ED24/1`): 21 scenes, 252 body/component states, 1,029
  pickables, 84 existing projectiles, 48 converted pickables, 24 generated debris.
  Actual Health/Damage/OnFire components cover invulnerability, death, absent
  components, existing fire, mass and stance. Converted items also receive the
  original second impulse. Generated debris is excluded from that pass.
* `drops.json.gz` (`BD24/1`): all 1,024 contents entries, 104,370 sequential
  operations, exact packed values/counts/debris flag and base/leaf RNG before and
  after each call. 47 pure class transforms are separately checked against all
  262,144 packed data values (12,320,768 original calls).
* `batch.json.gz` (`EQ24/1`): actual AddExplosion/Update, 6 scenes, 15 updates,
  9 processed batches, 4,231 pressure cells and 128 projectile states. Covers the
  fixed first-request anchor, per-axis four-cell bound, silent/mixed batches,
  same-batch and deferred chains, and existing debris pushed by subsequent batches.

The two metadata JSON files under `src/data` hold the actual explosion properties
and the exhaustively checked drop transforms; their hashes are bound by the
corresponding manifests. Bedrock resilience remains positive infinity. Unknown
contents alias the original AirBlock instance and its RNG index.

Reproduce from this checkout with the matching installed original game:

```powershell
pwsh -NoProfile -File tools/export_block_drops_reference.ps1
pwsh -NoProfile -File tools/export_explosion_reference.ps1
pwsh -NoProfile -File tools/export_explosion_dynamics_reference.ps1
pwsh -NoProfile -File tools/export_explosion_batch_reference.ps1
pwsh -NoProfile -File tools/export_block_drops_reference.ps1 -OutputDirectory target/explosion-reference-repeat
pwsh -NoProfile -File tools/export_explosion_reference.ps1 -OutputDirectory target/explosion-reference-repeat
pwsh -NoProfile -File tools/export_explosion_dynamics_reference.ps1 -OutputDirectory target/explosion-reference-repeat
pwsh -NoProfile -File tools/export_explosion_batch_reference.ps1 -OutputDirectory target/explosion-reference-repeat
python tools/check_explosion_fixtures.py --compare-other target/explosion-reference-repeat
cargo test-dev -- --include-ignored
cargo dev -- --verify-explosions
```

Run exports sequentially: they share the CPU assembly setup and runtime metadata.
The integrity checker also checks that substantive outcomes were exercised.

Scope: pressure propagation, destruction, debris creation, static postprocessing,
numeric body damage/impulse/initial ignition/shaking, pickable conversion and
existing-projectile impulses. Block behavior callbacks are empty. Fire creation
is tested; fire spread/burning ticks are absent. Particle comparison excludes
exhausted 2,000-particle replacement pools. Fuse ticks and server/client explosion
integration remain pending. The Update queue/batch loop is now checked by actual
original Update calls. Projectile CPU rules have separate evidence in projectiles24.
The shared drop overrides are integrated into server mining and fluid destruction;
the explosion kernel is not yet invoked by the playable world.
