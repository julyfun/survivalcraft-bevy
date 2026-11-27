# Survivalcraft 2.4.40.8 miner timing

`reference.json(.gz)` executes the installed, unmodified ComponentMiner.Update,
Dig, Poke and the DigTime getter, actual block GetDigValue/DestroyCell, item damage and partial-fragment
constructors. Nineteen traces contain 1,542 frames: bare hands, actual iron pick
and stone axe, bedrock, strict half/one phase, zero/large dt, release/restart,
changing cells/faces, forced/continuing pokes, creative mouse/touch and the default
creative speed. A glass block completes on frame 95 at 30 Hz, after twelve hits
of seventeen particles. The initial progress is zero; completion waits for a
phase crossing even when progress has already reached one.

Dependencies are initialized with controlled field values. AutoInteractRate is
zero. The impact dictionary and terrain view list are empty: partial systems are
actually constructed, while full-break particles are already independently
covered by blockdebris24. Challenging traces avoid unrelated survival hint UI;
the Survival dirt trace remains below its hint threshold. The private method is
called directly, not through ComponentPlayer.Update, so these are not controller
cooldown, full hint UI or full first-person-animation fixtures.

Miner.Update before Dig is an explicit stable tie order. Original Default-order
components can otherwise be tied; the server uses a deterministic phase order.
Engine.FrameIndex, game clock/delta and the constructor seed counter are controlled
inputs. No game method, CIL or calculation is replaced. Assembly hashes and the
reference SHA-256 are recorded in the manifest.

`digtime.json(.gz)` calls actual private CalculateDigTime through a closed
delegate for every registered target/tool pair, three modes and four strength
values: 798,768 calls. Another 7,740 actual IsLevelSufficientForTool calls cover
mode, mechanics flag and level. Null time means positive infinity. A small C#
helper only loops through the actual delegate; it contains no game math.

`src/data/miner24.json` records all 258 registered block dig methods, actual
resilience, tool powers and required player levels. All five generated fixture
files plus this table were independently regenerated and compared byte for byte.
Exporters: `tools/export_miner_reference.ps1` and `tools/export_miner_digtime.ps1`.
Replay: `cargo dev -- --verify-miner`.

Strength values are controlled ComponentLevel outputs. The full strength/stamina/
illness subsystem, controller action cooldowns, impact audio and hint UI remain
separate work. Rendering and genuine local/TCP authority are validated separately;
no managed fixture is presented as original device pixels.
