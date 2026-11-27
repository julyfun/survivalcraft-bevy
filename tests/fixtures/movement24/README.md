# Survivalcraft 2.4.40.8 movement reference

`reference.json` is produced by executing the installed original `ComponentLocomotion.NormalMovement` followed by `ComponentBody.Update` at **1/30 s**, the port server tick. It is not a transcription of their equations. The manifest pins original executable/engine/entity hashes, Database.xml, BlocksData.txt and the raw JSON SHA-256. Repeated exports were byte-identical.

The fixture covers **17 scenarios / 1,410 frames**: standing, forward/backward/diagonal walking, an in-place jump, a one-metre wall without jumping, normal/touching/late/negative-coordinate/Z-axis/chunk-boundary one-metre jumps, a two-metre wall, a low ceiling, a snow layer, an extra airborne jump request and stopping on ice. Each frame stores feet position, velocity and original StandingOnValue.

The inherited Player template is resolved from original Database.xml. Baseline: BoxSize=(0.5,1.77,0.5), eye offset=0.875×1.77, MaxSmoothRiseHeight=0.51, target WalkSpeed=3.1, JumpSpeed=4.5, AccelerationFactor=1, InAirWalkFactor=0.4, AirDrag=(0.25,0.25), SpeedFactor=1. Ground block friction/collision/smooth-rise values come from actual original block instances and LoadBlocksData. Sound output is silenced through the sound-material names; no movement method or IL is patched. Services contain no dynamic bodies or moving block sets. Fluid, crouch, embedding recovery and player vital/clothing modifiers are outside this fixture scope.

```powershell
# Requires the installed pinned game; accepts -PackageDirectory for an extracted installation.
pwsh -File tools/export_movement_reference.ps1
pwsh -File tools/export_movement_reference.ps1 -OutputDirectory target/movement-reference-repeat
python tools/check_movement_fixtures.py --compare-other target/movement-reference-repeat
# Replay original snapshots without the installation or GPU.
cargo dev -- --verify-movement
cargo test-dev -- --include-ignored
```

The Rust `locomotion.rs` solver is also used by `authority.rs`; `movement_parity.rs` compares every position/velocity component and standing value. The comparison permits 0.00002 m / m/s floating error, but the current **maximum observed error is zero** across every frame. Authority tests separately submit normal input intents over local queues and real TCP, climb onto the platform, compare client snapshots, and preserve airborne body state on reload.

The original in-place jump peaks at feet Y=65.87169 from Y=65.0. Smooth rising enables a one-metre ascent; increasing the jump impulse is not required. Merely walking stops at X=1.75 against the platform beginning at X=2. A two-metre wall remains impassable. Under a ceiling whose underside is Y=67, feet stop at about Y=65.23 with the 1.77 m body.

See [results](../../../validation/movement24-report.json), [REA CIL identities](../../../validation/movement-rea-evidence.json), and [acceptance notes](../../../validation/movement-2026-11-25.md). The playable isolated course is `cargo dev -- --movement-course --play`. It resets its dedicated course save on each launch.
