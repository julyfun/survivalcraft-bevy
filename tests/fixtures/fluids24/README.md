# Original liquid-body oracle

Windows Survivalcraft 2.4.40.8, executable SHA-256
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

```powershell
pwsh -NoProfile -File tools/export_fluid_reference.ps1
pwsh -NoProfile -File tools/export_fluid_reference.ps1 -OutputDirectory target/fluid-reference-repeat
python tools/check_fluid_fixtures.py --compare-other target/fluid-reference-repeat
cargo dev -- --verify-fluids
cargo test-dev -- --include-ignored
```

F24/1 executes the installed original `NormalMovement`, `ComponentBody.Update`,
`UpdateImmersionData`, `GetSurfaceHeight` and `CalculateFlowSpeed`. It records 22
scenes / 3930 body frames, 96 level heights/friction values, 1013 sequential
surface/flow queries (including the 1000-entry cache limit), and 512 nine-cell
neighborhoods passed through the original fluid vertex-height helpers and actual fluid mesh generator (top UVs, quantized coordinates and triangle indices). It does
not generate expectations from Rust equations.

Original body/locomotion base values come from B24/1's three template profiles.
Empty sound dictionaries and a pre-set fluid-effects flag suppress presentation
allocation only. Body yaw is fixed and water turn/sway properties are left at
zero. No locomotion, buoyancy, drag, collision, fluid sampling or noise method is
replaced or patched. Runtime liquid spreading is outside this oracle.

For non-unit friction (kelp/seagrass: 3), the original samples 1D noise using
`6 * Time.FrameStartTime + body.GetHashCode() % 1000`. The oracle supplies a wall
clock adjusted for that actual object hash so the input equals
`6 * GameTime + 17`. This controls environmental inputs without replacing the
branch. The authoritative game uses simulation time and stable entity ID modulo
1000 instead of wall time and runtime object identity; that choice survives
save/reload and is part of deterministic server simulation. Plain water and
magma have friction 1. Water-family IDs are 18, 226, 229, 232 and 233; magma is 92.
The collidable urchin/starfish models are not exercised by body traces here.

All 3930 compared positions, velocities, immersion depths/factors, stance and
standing/fluid states are equal. Query heights/types/flow vectors and all 512
corner/texture-direction and generated UV/position/index results are also equal. Two fresh original exports
are byte-identical. Raw reference SHA-256:
`cb36b2caa560a00ee1913fdc5a80893affc10bec94c6d512f459ee2c6362914f`.

```powershell
cargo dev -- --fluid-course --play --host 127.0.0.1:7779 --save-dir target/fluid-visible
python tools/verify_fluid_server.py --address 127.0.0.1:7779 --output validation/fluids-tcp-visible.json --linger 60
```

The course has a deep basin, bank and a shallow pool with stepped levels. It has
a distinct resettable save identity. The external TCP probe sends ordinary
protocol-3 input only and observes float/jump/dive/resurface snapshots.
