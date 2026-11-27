# Original dynamic-body oracle

Windows Survivalcraft 2.4.40.8, executable SHA-256
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

```powershell
pwsh -NoProfile -File tools/export_body_reference.ps1
python tools/check_body_fixtures.py
pwsh -NoProfile -File tools/export_body_reference.ps1 -OutputDirectory target/body-reference-repeat
python tools/check_body_fixtures.py --compare-other target/body-reference-repeat
cargo dev -- --verify-bodies
```

The exporter constructs actual original ComponentBody/Locomotion/SubsystemBodies
instances. It registers bodies through original AddBody and preserves the original
eight-metre spatial areas and PositionChanged updates. It invokes NormalMovement
for every actor first, then ComponentBody.Update in an explicit order, matching the
original Locomotion=1 / Body=2 phases. CollidedWithBody handlers count actual events.
Empty entity component lists give noise a valid entity without adding AI listeners;
audio is queued but not played. There are no physics IL patches or GPU resources.

Physical base parameters come from the actual database's entity and component
inheritance, including Player, Cow and Horse. Non-player randomized movement scaling
is deliberately excluded. Tests configure base movement, rather than claiming to
reconstruct full creature Load, AI, health or species spawning.

`reference.json` uses B24/1: **21 scenes, 2,400 simulation frames, 5,100 individual
body states**. Scenarios include both integration orders, equal/unequal mass pushes,
head-on contact, three-body chains, initial overlap, falling onto a player or Cow,
standing on a moving body, a wall, negative coordinates, spatial-area crossings,
high-speed substeps, crouch, idle ground drag and the velocity setter cap between
two bodies' updates. Each state records position, velocity, standing value/body,
standing velocity, cumulative contact events, crouch/target and crushed time.

Zero WalkOrder and absent WalkOrder are separate cases: the latter preserves
velocity during locomotion and applies original ground drag after body integration.
The heavy-impact case also verifies that Body.Update invokes the capped Velocity
setter even with zero external impulse.

The manifest pins the complete raw output, original assemblies, BlocksData and
Database. Repeated exports must be byte-identical. Current trace SHA-256:
`7593affee311a0852636ce3e03ded2bb6729d96a00fde077247bd8f2fcdd5853`.

Server integration deliberately resolves equal-phase bodies by stable player IDs,
then creature IDs. The original SubsystemUpdate uses object hash codes for that
tie; the two reference orders exercise the same original solver under both orders.
Spatial-area member ordering, support identity/velocity and animal body state are
saved so an unchanged roster/input stream can continue the same trajectory.

```powershell
cargo dev -- --body-course --play --host 127.0.0.1:38778 --save-dir target/body-course-playtest
python tools/verify_body_server.py --address 127.0.0.1:38778
python tools/verify_body_server.py --address 127.0.0.1:38778 --cow
```

The isolated arena has a wall, a Cow and a Horse. The first probe moves the visible
host player to the wall, the second walks to and pushes the Cow. Both send only
normal input intents. Reset the arena before repeating the wall probe.

Remaining scope includes moving block sets, parent/mount relationships, external
impulses/shaking, fluids/buoyancy, ice embedding, randomized creature traits and
full AI/combat. The three original base profiles are checked against runtime XML
loading when original assets are available.
