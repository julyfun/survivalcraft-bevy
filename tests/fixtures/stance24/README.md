# Original stance and recovery reference

Windows Survivalcraft 2.4.40.8. The executable is pinned to
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
`manifest.json` includes Engine/EntitySystem hashes, actual BlocksData/Database,
Slab/Stairs model hashes, raw trace SHA-256 and the ordered recovery offsets.

```powershell
pwsh -NoProfile -File tools/export_stance_reference.ps1
python tools/check_stance_fixtures.py --pack
pwsh -NoProfile -File tools/export_stance_reference.ps1 -OutputDirectory target/stance-reference-repeat
python tools/check_stance_fixtures.py --compare-other target/stance-reference-repeat
cargo dev -- --verify-stance
```

The exporter executes unmodified original NormalMovement, ComponentBody.Update
(including MoveToFreeSpace and FindCrouchCollisionBoxes), and HumanModel's actual
CalculateEyePosition. Male player template dimensions/properties are loaded from
the real database, SpeedFactor is 1, bob/sleep are zero. Audio is queued in the
original SubsystemAudio, but not played. No GPU is initialized. Original model
initialization uses the CPU/source-tagged buffer adapter from shapes24.

ComponentGui's toggle gate and ComponentPlayer's input mapping are represented by
the harness: Shift toggles, entering crouch requires standing, movement is normalized
in three dimensions before extracting its horizontal components, and crouch applies
the original 0.66 walk-order multiplier. These two mappings are source-derived;
the harness does not pretend to execute the full GUI or player update graph.

`reference.json` uses ST24/1 and has 30 scenarios / 3,390 frames at 30 Hz: standing
and crouch transitions, backwards movement, jump-to-stand, an ignored air toggle,
one-metre/upper-slab passages, standing blocked, forced re-crouch, four directional
and diagonal ledge guards, embedded walls/corners/ceiling, full crushing, Shift/Space
held input normalization, negative coordinates, a chunk seam and four camera yaws.
Each frame records feet, velocity, standing block, current/target stance, crushed
time and the actual original eye position.

`free-space-offsets.json` is the real ComponentBody static field after its .NET
sort. Equal-distance tie order is retained rather than assuming Rust's sort has
the same ordering. The checker copies those 125 immutable offsets byte-for-byte
into `src/data/free-space-offsets24.json`. Physics and terrain queries remain Rust
code. Runtime does not call the original assemblies.

Current coverage is static terrain with the male healthy baseline. Dynamic bodies,
moving blocks, ice embedding, fluids/buoyancy, female/gear/stat modifiers, sleep/bob,
and complete health or creature simulation remain separate work. Body recovery's
crushed timer is compared directly; authoritative damage is tested independently.

```powershell
cargo dev -- --stance-course --play --host 127.0.0.1:38777 --save-dir target/stance-course-playtest
python tools/verify_stance_server.py --address 127.0.0.1:38777
```

The isolated course has a one-metre tunnel, a parallel upper-slab tunnel and a
three-metre ledge. It resets only its own distinct save on startup. The external
probe sends protocol-3 input intents, never positions, world edits or inventory.
