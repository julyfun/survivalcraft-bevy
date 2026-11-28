# Original animal driving layer, Survivalcraft 2.4.40.8

These fixtures execute the actual original `ComponentPilot`, `ComponentAutoJump`,
`ComponentLocomotion` and, in coupled traces, `ComponentBody`. They are not outputs
of a second implementation. REA metadata/CIL anchors are recorded separately in
`validation/navigation-rea-evidence.json` (20 complete methods).

Reproduce in fresh PowerShell processes from the repository root:

```powershell
pwsh -File tools/export_navigation_reference.ps1
pwsh -File tools/export_autojump_reference.ps1
pwsh -File tools/export_creature_motion_reference.ps1
cargo dev -- --verify-navigation
```

The original installed package, imported content and existing reference setup are
required. `-PackageDirectory` selects another installation; `-OutputDirectory`
keeps an independent capture. Case dictionaries have canonical key order. The
eight JSON/gzip/manifest files were independently reproduced byte for byte.

* `pilot.json`: 14 traces / 1,404 updates and 176 terrain safety queries. Includes
  arrival, stuck detection, turn, height/ray gates, flying/swimming and body
  avoidance, cached orders and RNG. Forward vectors come from actual matrices;
  their signed zero is significant to `atan2`.
* `autojump.json`: 18 traces / 972 updates, including strict thresholds,
  collision/body-contact suppression, crouch, NoAutoJump, ceilings, direction,
  existing jump orders, negative coordinates and Horse's 0.7 jump strength.
* `motion.json`: 12 isolated Locomotion traces / 1,440 updates and five actual
  Pilot → AutoJump → Locomotion → Body routes / 1,500 updates. Cow/Horse cross
  a one-metre obstacle; two metres and dangerous spikes stop the cow.

`src/data/navigation24.json` contains 77 inherited locomotion profiles and 258
registered block properties. Original ShouldAvoid is evaluated for all 262,144
data variants of each registered block (67,633,152 calls), then compressed to
period/run metadata. This extraction count is not an exhaustive Rust comparison;
Rust compares the captured safety cases and driver traces.

Reflection initializes declared inputs before each original trace. Coupled body
traces declare Engine.Time frame start/duration/index alongside game time: the
server deliberately uses its simulation clock for the existing body sleep
interval. No original method is patched. Pure motion cases also include flying,
swimming, ice slip, stun/death, look, turn and quaternion wrap; they do not prove
complete aquatic/flying animal AI, mounts, player/VR, noise recipients or ice
embedding. Current production animal goals still use the previous grazing target
generator; original behavior selection and pathfinding are a subsequent phase.

Production proof is separate: `tools/verify_navigation_server.py` uses actual
server processes and ordinary TCP Input/Save only after initial course creation.
The native course uses the same authority and observes rather than teleports.
