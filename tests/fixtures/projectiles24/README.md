# Original projectile execution evidence (PJ24/1)

`reference.json.gz` records actual 2.4.40.8 AddProjectile, Update, Save and Load
calls: 39 scenes, 2,225 frames, 9,097 projectile states. Every contents entry
(0–1023) is flown in the air. The runtime property table records the original
damping, tip, disintegration, stickiness, target resilience and 16 power variants.
The manifest binds both fixture and metadata SHA-256, plus the exact original
assemblies and BlocksData.txt.

The oracle uses actual terrain/body raycasts, DamageItem, OnFire components,
initial fire placement, pickable creation and deferred removal events. Splash
and sizzle audio use the actual embedded package index and PlayRandomSound;
clip, pitch, volume, time, pan and the independent audio RNG are compared.

Projectile subclasses change only GetHashCode to make periodic fire checks
repeatable. No projectile, collision, storage, damage or ignition method is
patched. Projectile RNG is seeded 42; audio RNG 31415. Four subsystem-only
reloads call actual Save/Load and then explicitly seed the fresh projectile
subsystem 42; they do not reload the other subsystems or claim original full
world RNG persistence.

```powershell
pwsh -NoProfile -File tools/export_projectile_reference.ps1
pwsh -NoProfile -File tools/export_projectile_reference.ps1 -OutputDirectory target/projectile-reference-repeat
python tools/check_projectile_fixtures.py --compare-other target/projectile-reference-repeat
cargo test-dev -- --include-ignored
cargo dev -- --verify-projectiles
```

Exports share metadata/runtime files with other CPU oracles; run sequentially.
Both independent exports match byte for byte, including the manifest. The
integrity checker requires substantive outcomes, including arrow sticking,
disintegration, tool wear/destruction, ordered multi-item removal, missing/invalid
chunk freeze, TTL, water skipping/cancellation, fire/magma explosions, body-first
versus terrain-first selection, initial ignition and all reload resets.

Scope: projectile flight, collision response, initial ignition, item conversion,
storage and queued effects. Bodies are tested below the high-speed attack
threshold; attack/armor and projectile block behavior callbacks remain required
World hooks, with empty block callbacks in this fixture. Particle system creation,
trail parameters/position/stopping and queued audio are checked, but their GPU
rendering, particle simulation, material impact audio and device playback are not.
This module has not yet been connected to the playable server/client world.
