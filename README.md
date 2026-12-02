# Survivalcraft 2 in Bevy

A playable, partial desktop port of the Windows Store game **Survivalcraft 2.4.40.8**. The game loop, terrain, input, rendering, crafting, and save handling run in Rust with Bevy 0.20.1. The original executable is needed only to import content.

Apple Silicon macOS can build and run natively with Metal. After supplying the
imported runtime assets, launch `./tools/play.sh` (Rust 1.97.1 and Xcode tools
required). This retains Bevy's development dynamic linking and the shared
authoritative server. [macOS setup and external-disk caches](docs/macos.zh-CN.md).

[中文 1:1 复刻计划与 AI 交接](PARITY_PLAN.zh-CN.md)

An unconfigured dedicated server now waits for its first visitor to create the
world through the existing client form. The server grants one connection a
creation lease, validates the proposal and saves before admitting players;
other visitors wait and can take over if the creator disconnects. Restarting
loads the same world directly. Protocol **48** is required on both ends.
[Dedicated setup and launch commands](docs/server-world-setup.zh-CN.md).

Basic electricity now runs in the shared authoritative server: wire, battery,
switch, button, bulb and six four-bit logic gates, including pulses, partial-face mining,
support loss, replicated state and save/reload. Settled circuits use no per-element
polling. Open `--electricity-course --save-dir <new-private-directory>` for a playable
scene. [Architecture, acceptance and remaining scope](docs/electricity-runtime.zh-CN.md).
Mechanism completion takes priority over exact visual/audio polish.
Gates support normal placement, right-click rotation, mining, support loss and
save/reload. Use `--logic-gates-course` for a fresh private inverter scene and
gate inventory. [Gate rules and acceptance](docs/logic-gates.zh-CN.md).

Press G to adjust battery, switch and button voltage in owned inventory or nearby
world blocks. The server checks observed contents, ownership, occlusion and the
original strict three-metre edit reach; ordinary save/reload preserves the data.
Use `--voltage-editor-course --save-dir <new-private-directory>` for a private
playable scene. [Voltage editing rules and acceptance](docs/voltage-editor.zh-CN.md).

Fixed and adjustable delay gates now use the same authoritative event scheduler.
Direct chains, wire separation, bounded signal histories, rotation, tuned drops
and restart rebuilding follow the original game. Press G on an adjustable gate to
edit its delay, or use `--delay-gates-course --save-dir <new-private-directory>`.
[Delay rules and verification](docs/delay-gates.zh-CN.md).

Counters and SR latches now run on the shared authority, including separate count /
overflow outputs, clocked and asynchronous inputs, normal mounting and rotation,
and original per-cell memory. Worlds using circuit memory save format 8; older
worlds keep formats 2..7 and all remain readable. Original import, mode changes,
chunk reload and restart preserve the memory lifecycle. Use
`--stateful-electric-course --save-dir <new-private-directory>` for a private scene.
[Stateful circuit rules and verification](docs/stateful-electric.zh-CN.md).

Digital/analog converters and five through-wire cube materials now work on the
shared authority. A converter pair can send four bits through an opaque wall;
through cubes also bridge different surface-wire colors. Use
`--converters-course --save-dir <new-private-directory>` for a complete playable rig.
[Converter and through-wire rules](docs/converters.zh-CN.md).

Client text uses Fluent catalogs with per-message English fallback, stable item IDs,
and licensed Unicode fonts. Use `--locale zh-CN`, or press L on the Settings page.
[Internationalization conventions and checks](docs/i18n.zh-CN.md).

Inventory labels use original bitmap metrics and imported rounded draw queues,
with drag/split feedback and hidden-panel hit-test filtering. The i18n foundation
passes 137 tests, strict Clippy, six native language-switch captures and independent
inventory/crafting/furnace TCP probes. Later phases below add chests, source
hotbar capacity and root UI scaling; full inventory/HUD parity and translation remain open.
[Evidence and boundaries](validation/inventory-i18n-2026-11-28.md).

Running `cargo dev` opens a disconnected menu. Play lists local worlds; New World
accepts the original name/seed constraints and five creation modes. Create, load
and save/leave run through a background worker and the same authoritative
ServerApp. The save lease is held continuously from loading through final save.
Menu-created worlds store their settings in format 5 under `Worlds/World*`;
legacy format 2/3/4 saves remain readable. `--play` retains direct CLI launch.
World properties now edit the name and six modes, with Cruel locking and abandon
confirmation. Ordinary continent worlds preserve independent normal and creative
inventories in format 6. Offline edits require the server's save lease and a fresh
draft; recoverable transactions coordinate Adventure snapshots and the main save.
Player setup, non-default starting positions and world-options UI remain open.
[Properties evidence and unsupported transitions](validation/world-properties-2026-11-29.md).
[Lifecycle evidence](validation/world-lifecycle-2026-11-29.md).

Sleep and fatigue now run in the shared authority. The C body panel submits logical
sleep requests; terrain eligibility, forced sleep, waking, rest, healing and personal
respawn points stay on the server. All living players must be asleep for the original
20 × 0.05-second world updates. Saves containing this state use format 7 and older
formats 2..6 remain readable. Original 18/32 fonts and centered overlays are integrated;
Unicode text entities survive fades. Lying animations remain open.
[Runtime evidence and clock adaptations](validation/sleep-runtime-2026-11-29.md).
[Historical source execution gate](validation/sleep-source-2026-11-29.md).

Vital stats are now playable through the C body panel: seven bars, four multiplier
breakdowns, insulation, eight scrollable help topics and the self-injury button.
The authority owns inspection values, self-damage, death/drop/respawn and transient
subscriptions. Help dialogs keep the world running and suppress gameplay input.
English and Chinese resources share the Fluent catalog contracts. This phase passes
185 tests and strict Clippy, four native replays with 70 GPU captures, and four
dedicated server runs with two TCP clients plus two real prior-version save readers.
[Runtime evidence and remaining limits](validation/vital-stats-runtime-2026-11-29.md).
[Historical source gate and UWP constructor limit](validation/vital-stats-source-2026-11-29.md).
[Device-independent gameplay boundaries](docs/device-independent-gameplay.zh-CN.md).

Death now drops the inactive normal inventory after switching to Creative, alongside
outer clothing layers and personal crafting contents in the original component order.
Creative catalog entries remain intact. Actual world-property switches cover all six
modes over local and TCP authority; four dedicated runs also check reload and respawn.
This phase passes 188 tests and strict Clippy without changing protocol or save schemas.
[Source comparison, reproduced old loss and limits](validation/death-inventory-2026-11-29.md).

All six inventory backgrounds now use the same original opaque rounded bevels.
The old source exporter mistook a missing PowerShell hashtable key for its Clear method;
corrected XML execution preserves historical evidence and fixes bags/crafting/chests.
Creative and clothing panels also replace their approximate rectangular borders.
[Source execution and native regression](validation/inventory-panel-2026-11-29.md).

The statistics page toolbar now shares ordinary inventory drag/single/split gestures,
world throws and Q. Help dialogs block transfers while preserving the split source;
changing panels clears it. Hidden crafting slots cannot receive special-click moves.
Eight local/TCP/DPI event cases match executed original traces; four native runs
add 88 GPU captures and saved-drop checks. Full regression passes 190 tests and Clippy.
[Evidence, input boundaries and remaining observations](validation/stats-inventory-2026-11-29.md).

Windows atomic saves now retry brief replacement conflicts within a 500 ms window,
reusing the same complete synced temporary file. Persistent conflicts remain errors;
old contents and readonly attributes stay intact. The change passes 193 tests and
strict Clippy, real handle faults, four dedicated two-client cases and an old reader.
[Failure reproduction, policy and limits](validation/atomic-save-2026-11-29.md).

World entry now waits for current terrain GPU resources and queued render/compute
pipelines, with epoch checks across world replacement and a cancellable loading
cover. Six native runs verify direct entry, creation, saved-world reload and world
switches; 116 captures, 60 source inventory frames, 196 tests and strict Clippy pass.
The input replays wait for real authority/save/snapshot boundaries before comparing
inventory. [Reproduction, negative controls and remaining scope](validation/entry-readiness-2026-11-29.md).

Ordinary inventory drags now load bows, already-cocked crossbows and muskets through
the shared authority, before merge/swap handling. All 175 additional legal weapon
draw states use captured original models, with stable localization identities.
Original behavior probes, four local/TCP race cases, four native language/DPI
replays and 203 tests cover this phase. The G panels below extend this with cocking;
aiming and firing are connected in the ranged phase below. [Evidence and transaction adaptation](validation/item-processing-2026-11-29.md).

Press G with a bow, crossbow or musket selected to open its dedicated panel.
Drag the crossbow string to cock it; an incomplete pull springs back on release,
while a full pull latches and accepts a bolt. The server validates each pull against
the observed owned slot and a transient gesture. Original layouts, instructions,
custom model views and vertical wear bars are captured independently; rendering,
input and localization stay in the client. This phase passes 208 tests, strict Clippy
and four native courses with 68 source states and 44 captures. That phase used protocol 35;
the current ranged phase uses protocol 36, with saves still format 7.
[Source execution, native replays and remaining limits](validation/weapon-editor-2026-11-29.md).

Hold right-click to aim a loaded bow, crossbow or musket; release to fire. The
shared authority owns draw timing, hammer, ammo, wear, muzzle collision and all
projectiles. Real hits feed armor, PVP policy, animal aggro, death, XP and saved
ranged statistics. G opens the existing loading panels. Cancel, input expiry and
disconnect never turn into release shots. Original sights, first-person aim orders,
gun smoke and audio are displayed from read-only server events.

The original aiming/launch gate remains frozen: 206 traces / 566 frames and 102
launch cases. Added smoke execution compares 720 frames / 36,000 particle states
bit-for-bit. This phase passes 214 tests and strict Clippy, 28 authority cases,
four native courses (80 states / 52 captures), an original editor regression, and
four independent server processes with two TCP clients and actual restarts.
Fire-arrow trail rendering and complete first/third-person animation remain open.
[Runtime evidence and limits](validation/ranged-runtime-2026-11-29.md).
[Historical source gate](validation/weapon-aim-source-2026-11-29.md).

Current protocol is **36**. Single-player, hosting and dedicated TCP servers
share the authoritative Core; debug scene/geometry injection is confined to
explicit isolated capture modes. [Architecture and real-process checks](validation/server-client-architecture-2026-11-27.md).

Drag food onto the body in the C panel to eat. The authority now applies original
nutrition, repeated-food satiation, risky-food refusal and bucket returns;
held right-click no longer bypasses that processing. Disease duration, nausea,
delayed injury, movement restrictions, forced look, voice sounds and statistics
are server-owned. Save/load retains disease duration and resets original transient
effects. Notices use language-independent reasons and client Fluent catalogs.
Use `--verify-feeding`. Mobile input remains future work; the domain code has
no UI, renderer or device dependency.
[Feeding, sickness and acceptance limits](validation/feeding-2026-11-29.md).

Inventory items can now be dragged into the world from bags, creative entries,
crafting results, furnaces, chests and clothing. The server validates the observed
source and owns removal, eye origin and the original 12 m/s throw. Whole recipe
batches and outer clothing layers remain intact. Q also works inside inventory
panels through its separate original 8 m/s player action. Source perspective and
unprojection replace the fixed 75-degree camera. Use `--verify-world-drop`.
[Evidence and remaining interaction limits](validation/world-drop-2026-11-29.md).

The toolbar now follows the source seven survival slots and seven to ten creative
slots, with original 72-unit cells and virtual root scaling (`--ui-scale 0.5..1`,
default 0.7). The authority clamps selection and drops hidden contents once when
capacity shrinks, preserving the sixteen bag addresses and legacy saves. Clients
request logical capacity; device pixels and DPI remain client concerns. Use
`cargo dev -- --verify-hotbar`. [Evidence and limits](validation/hotbar-2026-11-29.md).

World rules now distinguish the six original modes, including Harmless factors,
Cruel death persistence and a real authority-owned AdventureRestart snapshot.
Use `--mode Harmless`, `--mode Adventure --adventure-respawn false`, or
`--load-save FILE` to reload a specific save with its stored settings. Explicit
CLI rules use save format 4; menu-created worlds use 5. Worlds with a stored inactive
inventory use 6; untouched legacy worlds keep their prior format.
Death labels use Fluent. World browsing, creation and mode editing are available.
[Mode rules, snapshot boundaries and acceptance](validation/modes-2026-11-28.md).

Authoritative 16-slot chests now support shared storage, drag/split/withdraw,
original placement faces, physical item/projectile collection and one-time
contents drops. Stable identities and save format 3 protect persistent chest
contents; empty legacy worlds keep format 2. Desktop UI uses the original grids
and Fluent labels. Mobile is a future target: input/UI remain separate from
container rules and persistence; no mobile UI or touch work is included.
[Chest evidence, commands and remaining limits](validation/chest-2026-11-28.md).

Animals now run authoritative Chase, terrain A-star and the complete Pathfinding
state machine. Automatic bull aggro drives real model-hit-frame NPC damage,
player death, one-time drops and respawn. 80 original routes, 2,160 path-state
frames and 7,200 chase/attack frames match with zero error; 134 tests, strict
Clippy and 41 authority groups pass. Concrete template identity selects original
models and skin overrides. Real TCP/restart and native capture evidence is
[documented with remaining behavior/storage limits](validation/chase-2026-11-28.md).
Use `cargo dev -- --verify-chase`, `cargo dev -- --verify-pathfinding`, or an
isolated `cargo dev -- --capture-chase --save-dir target/chase-demo`.

Ordinary melee now triggers the original RunAway behavior and shared pain/idle
voice cooldown. Safe-place scoring, attacker memory, path completion and removal
follow the source; reconnecting a player cannot revive its removed body reference.
7,500 original frames match with zero error. Two real server processes verify
flight, per-listener sounds and reload; the existing three-process melee/death
probe also passes with reactions enabled. Autonomous attacks and the remaining
fear/herd/feeding behaviors remain open.
[Evidence and adaptation boundaries](validation/fear-2026-11-28.md).

Ordinary melee now uses server-selected body targets, two-metre reach, terrain
occlusion, original hit chance/cooldown, armor, impulse, tool wear and kill XP.
Source hit-value particles use the decoded original font. Three real server
processes with two TCP clients verify injury/death saves, corpse rewards,
PVP, restart and respawn; native captures include actual audio sinks.
The phases above add flee reactions and autonomous chase/attacks.
[Evidence and limits](validation/combat-2026-11-28.md).

Animals now choose original random-walk destinations, switch their walk/look
behavior pair, turn their heads and emit authoritative idle/rare calls. The old
circle target generator is removed. 6,300 original frames (2,400 coupled to real
bodies) and 5,544 voice calls match with zero numerical error. Full fear/chase,
feeding/herd behavior remains open; the later Chase phase adds attacks and A-star.
[Evidence and scheduling boundaries](validation/behavior-2026-11-28.md).

Animals now use original authoritative Pilot, AutoJump and NPC Locomotion:
turning, body avoidance, hazard checks and fractional jumping. Original coupled
Cow/Horse routes cross a one-metre block and stop at two metres or dangerous
blocks. 127 tests, strict Clippy, 41 authority groups, dual TCP/restart and native
captures pass. The later phase above replaces grazing goals with the original
walk/look pair and Chase/path search; complete behavior AI remains open.
[Evidence and adaptation boundaries](validation/navigation-2026-11-28.md).

Four-legged animals now use original walk/trot/canter phases, bob and head/leg
poses, with authoritative footsteps, independent injury tint and corpse fade.
2,700 original frames have zero scalar error; 17,100 bone matrices, source sound
queues and load-reset checks pass. Native walking, injury, fade/removal and real
TCP mid-fade restart pass. NPC attack damage is added above; full behavior AI remains open.
[Evidence and limits](validation/quadruped-2026-11-28.md).

Animal loot now uses 73 original inherited profiles, the fire state at the corpse
deadline and persisted one-time drops. The authority emits death puffs; clients
render the original particle texture and four-legged corpse bones. 584 loot cases,
18,000 particle states and 432 original bone matrices pass, alongside real TCP
restart and native captures. Full animal AI remains open; live gaits and corpse
fade were completed in the later phase above.
[Evidence and scope](validation/death-2026-11-28.md).

Health, oxygen, recovery, environmental injuries, death drops and delayed respawn
now run on that shared authority. Death preserves a corpse instead of immediately
refilling the player; Respawn is a parameterless, server-validated request.
11,170 actual original update frames, death camera/overlay/drop probes, 120 tests,
strict Clippy, 41 authority groups, real TCP restart and native routes pass.
[Evidence and unfinished death/combat presentation](validation/health-2026-11-28.md).

Food and stamina now run on the authority, feeding fatigue into movement, jumps
and digging, with original recovery, periodic starvation, water exhaustion,
temporary density and the owning player's panting loop. 15,250 original update
frames and 3,841 coupled body frames pass; 118 tests, strict Clippy and 41 authority
groups pass. Real tired-state server restart, dual TCP and native fatigue/recovery
routes pass. Client intents and the normal HUD remain unchanged; protocol 22
only adds a read-only view. [Evidence, clock/RNG adaptations and limits](validation/metabolism-2026-11-28.md).

Server-owned level/clothing factors now drive walking, pitched water movement,
ordinary jump height and digging strength. Ladders keep their original base jump
speed. 78,984 original factor comparisons, 60 dig-time calls and 3,600 movement
frames pass; 115 tests, strict Clippy and 40 authority groups pass. Real dual TCP
and native routes cover taking shoes off/on, jump height, a one-metre wall and
server restart. Later phases integrate physiology and sleep; full game parity remains unfinished.
[Evidence and scope](validation/level-2026-11-28.md).

Wood/iron ladders now use original thin meshes/collision, side placement,
support removal, attachment/cooldowns, climb/down/jump and authoritative sounds.
Thirty original movement cases and 1,440 full body/model frames match within a
2e-6 vector tolerance; 405,798,912 original face calls preserve valid results and
invalid-index outcomes. 112 tests, strict Clippy and 39 authority groups pass,
including real mid-climb server restart and 15 native AudioSinks. Original device
volume/pitch clipping also replaces unchecked playback amplification.
[Evidence and remaining scope](validation/ladders-2026-11-28.md).

Player footsteps now follow original gait phase, relative platform velocity,
terrain/water material and wet-feet layers through the authoritative sound path.
4,584 original calls / 7,896 sounds and 1,440 model-update frames match. 108 tests,
strict Clippy and 38 authority groups pass; real TCP restart/continuation and 25
native AudioSinks cover the walking/wading route. Ladder/SlipSpeed callers,
animal gait, noise recipients and full human animation remain unfinished.
[Evidence and limits](validation/footsteps-2026-11-28.md).

Mining impacts now use original material names, clip order, pitch, distance/delay
and queue admission. The server selects and persists cosmetic sound sequences;
clients only play read-only events. 36,120 original calls, 67,633,152 material
getter evaluations, 4,097 pitch samples and 126 queue frames match. 106 tests,
strict Clippy, 37 authority groups, a real two-peer server restart and 13 native
AudioSinks pass. Footstep cadence, other impact callers and full shared audio
remain unfinished. [Evidence and architecture limits](validation/material-audio-2026-11-28.md).

Mining now follows the original elapsed-time progress and poke phase (protocol 20).
Nineteen original traces / 1,542 frames, 798,768 dig-time calls and 7,740 tool-level
checks match. Local/TCP owners each match all 95 glass-mining frames, including
twelve 17-particle hits and the final 50-particle break. Clients receive read-only
phase/time; hand poke increments and the original 0.2-second crack gate use those
states. Full controller cooldowns, strength/stamina and first-person
animation remain separate work; material impact audio is covered above. [Evidence and limits](validation/miner-2026-11-28.md).

At the block-fragment checkpoint, server-authorized emissions used protocol 19,
including source factories, collision/decay, texture quadrants and batched meshes.
25 original cases / 5,000 updates, 1,360 factory calls / 58,300 initial particles,
and 1,424 draw vertices match. The source leaf classifier now includes Mimosa 256;
air destruction skips drop RNG and fragments as in the original. Local/TCP normal
mining, distance gates, lossless batching, save/restart and native captures are
checked separately. Partial mining-hit timing, voxel lighting, custom palettes
and populated furniture designs remain unfinished.
[Evidence and scope](validation/block-debris-2026-11-28.md).

At the lightning checkpoint, natural lightning ran on the authoritative server: source sampling, ignition,
leaf suppression, explosions, strike statistics and save/reload behavior. Clients
render source bolt geometry/sky flashes and play timestamped thunder. 44 original
strike cases, 19,036 sampling passes, 13,590 line vertices and 72 sky colors match;
93 tests, strict Clippy and 34 authority groups pass. Two real server processes,
three independent TCP peers, six isolated GPU scenes and an ordinary server-driven
capture with a native AudioSink pass. Generic block-debris rendering was completed
in the phase above; public network hardening remains unfinished.
[Evidence and debug boundaries](validation/lightning-2026-11-28.md).

At the previous starfield checkpoint, the original 250-star field followed server calendar/weather: fixed seed,
pole stars, sizes/byte alpha, night/rain/fog brightness and seasonal rotation.
Actual original D3D11 WARP buffer/draw captures match 1,000 vertices, 1,500
indices and 1,056 draw states exactly. Original offscreen and production Bevy
pixel probes, depth controls, four normal world captures and day/night deep-water
routes pass. 90 tests, strict Clippy and 33 authority groups pass; authoritative
Core, protocol, environment and gameplay RNG remain unchanged.
[Star evidence and isolation boundaries](validation/stars-2026-11-28.md).

World models, avatars, particles, fire, thermometers and mining cracks now use
shared source fog rules; pickables/projectiles use original point-opacity fades.
336 original cases / 550 visible draws match exactly. 89 tests, strict Clippy,
33 authority groups, eight material variants (4,704 GPU pixels, max RGB error 1),
real TCP avatar rendering, rain/snow and deep-water regressions pass.
Core, transport and protocol were unchanged in that phase. First-person and wardrobe preview
exclude world fog; the earlier wardrobe reopen defect remains unverified.
[World material evidence and debug boundaries](validation/world-fog-2026-11-28.md).

Original directional sky geometry, cloud topology/UVs, seasonal sun/moon orbits,
twilight sizes/colors, moon phases and glows now render with height-fog masking.
352 original scenes match 45,056 dome and 20,588 batch vertices exactly.
The server supplies the read-only session clock used by cloud drift, including
late joins, pause and load reset. 88 tests, strict Clippy, 33 authority groups,
two independent TCP peers across a real server restart, 12 GPU scenes and four
production sky captures pass. Complete enhanced lighting remains unfinished. [Sky evidence and scope](validation/sky-2026-11-27.md).

The server now schedules precipitation/fog and owns
rain/snow exposure, wetness, temperature and campfire weather decay. Clients draw
the original four-particle shafts with imported rain/snow textures. 28 original
weather cases / 13,200 updates and 12 particle traces / 2,880 frames / 19,624 vertices
match; independent repeats, rain/snow two-TCP probes, native captures, 85 tests,
32 authority groups and strict Clippy pass.
Try `cargo dev -- --weather-course --play --save-dir target/weather-playtest`.
Listener-aware rain audio and rain/snow impacts now follow original-program
traces, including roof attenuation, particle lifetime, blending and depth rules.
Four native walking-route captures and five GPU material probes pass.
Thunder and snow/ice changes remain unfinished.
[Weather evidence](validation/weather-2026-11-27.md),
[rain audio and impact evidence](validation/weather-effects-2026-11-27.md).

Terrain now uses the original moving height-fog layer and anisotropic distance
haze, driven by authoritative weather. 1,440 original air samples and 10,080
point pairs match; native GPU probes and a production world capture verify the
terrain material. Liquid entry restores the existing underwater fog path.
That terrain milestone passed 86 tests including ignored tests. Sky and world
material coverage has since advanced as documented above.
[Air fog evidence and presentation adaptations](validation/air-fog-2026-11-27.md).

The server now owns year progression, seasons, daylight modes and moon phase
(protocol **15**). Seasonal climate drives terrain/water tints, body temperature,
liquid fog and wall thermometers. Original calendar replay has zero differences
across 513 season samples, 1,890 clock queries and 7,202 updates; two TCP peers,
pause/save/load and five native seasonal/night captures pass. 80 tests including
ignored tests, 31 authority groups and strict Clippy pass.
Try `cargo dev -- --calendar-course --time-of-year 0.625 --play --save-dir target/calendar-playtest`.
Weather, snow/ice simulation and deciduous phenology remain unfinished.
[Calendar evidence and load semantics](validation/calendar-2026-11-27.md).

Layered clothing inventory, armor, wear, original male models and wardrobe drag/drop
now run through the authority (protocol 14). Four independent original exports
repeat byte-for-byte; 28,042 recorded inventory/armor/wear/widget operations match.
Local/TCP observer replication, stale requests and saved armor RNG continuation pass.
Try `cargo dev -- --clothing-course --open-clothing --play --save-dir target/clothing-playtest`.
Body temperature and wetness now run on the server, affecting insulation, clothing
wear, hypothermia/overheat damage, notices and the original seven-state thermometer.
Original MessageWidget queue, blink and fade rules also run in the HUD.
Frost coverage and heat blackout use original geometry/byte colors over the
Bevy scene. Seven native render/resize captures and an authoritative cold-body
scene are checked; frost terrain-light sampling remains unfinished.
The original water-crossing overlay now uses camera-fluid surface detection,
game-time fade and view-dependent UVs. Eight native pixel captures and a normal
walk/dive/swim-out route pass. Original liquid haze now uses real Bevy 3D fog,
including depth/climate/night parameters, magma, sky hiding and air restoration.
An 8m ordinary-input dive and nine 3D pixel captures pass. Outdoor/weather fog,
full water particles/audio and voxel lighting remain unfinished.
[Liquid fog evidence](validation/liquid-fog-2026-11-27.md),
[water crossing evidence](validation/splash-2026-11-27.md).
Try `cargo dev -- --vitals-course --play --save-dir target/vitals-playtest`.
Clothing break debris, eating and portrait animation remain unfinished.
[Vitals evidence and limits](validation/vitals-2026-11-27.md),
[screen overlay evidence and limits](validation/overlays-2026-11-27.md),
[clothing evidence and limits](validation/clothing-2026-11-27.md).

Authoritative explosions and flying debris now run in normal gameplay (protocol 11),
including explosive furnace fuel, container chain reactions, match-lit fuses,
body damage/impulses, replication and saves. The client renders original item models
and the original 2,000-slot explosion particle pool. 65 tests and strict Clippy pass.
An isolated interactive course is available with
`cargo dev -- --blast-course --open-furnace --save-dir target/blast-playtest`.
Persistent world fire now burns and spreads on the server, drops real container
contents and replicates to peers. Face geometry and the animated world-fire atlas
follow original captures. Try `cargo dev -- --fire-course --light-fire --save-dir target/fire-playtest`.
Entity fire contact, five-check ignition, water extinguishing, fire/magma damage,
body match use and original body flame particles now run through the authority.
Try `cargo dev -- --on-fire-course --light-body` and press Play.
Campfire fuel/ice, global decay, stack/projectile collisions, support and chunk discard now run on the server. The client uses all 16 original campfire meshes and the original ten-particle flame system. Try `cargo dev -- --campfire-course --add-campfire-fuel` and press Play. [Campfire evidence and limits](validation/campfire-2026-11-26.md).
World furnace flames, distance-scanned world fire audio and original burnt-debris simulation are now connected to gameplay. Independent view budgets retain 15 debris systems / 4 sizzles per burn batch. Try `cargo dev -- --world-fire-course`. 65 tests, 27 authority groups, original repeat exports, production two-TCP probes and Vulkan visual acceptance pass. [World fire evidence and remaining scope](validation/world-fire-effects-2026-11-26.md).
Complete combat/death, avoidance AI and specialized projectile behaviors remain
unfinished. [Body burning evidence and scope](validation/onfire-2026-11-26.md). [Fire acceptance and scope](validation/fire-2026-11-26.md);
[explosion acceptance](validation/blast-integration-2026-11-26.md).

The playable game now uses a centralized authoritative ServerApp: single-player starts it locally, `--host` also accepts TCP peers, `--server` runs headless, and `--connect` opens a remote client. Server simulation owns terrain, movement, survival, inventory, crafting and saves. Enhanced Bevy lighting remains planned. See [multiplayer usage and scope](MULTIPLAYER.zh-CN.md). Bevy is pinned to the official latest stable release checked on 2026-11-25, [0.20.1](https://github.com/bevyengine/bevy/releases/tag/v0.20.1). `rust-toolchain.toml` selects Rust 1.97.1 for this checkout.

## Development builds

Use the project's fast-build aliases during development:

```powershell
cargo dev -- --seed 9217 --play
cargo dev -- --creative --flat --seed 42 --play
cargo test-dev -- --include-ignored
cargo build-dev
```

These enable Bevy's `dynamic_linking` feature and use `target/dev` for their artifacts. The dev profile enables incremental compilation, optimizes project code at level 1 and dependencies at level 3, and retains line-number debugging information. Windows uses the toolchain's `rust-lld.exe` linker. The first build compiles the engine; subsequent builds reuse it. This follows Bevy's [fast compile setup](https://bevy.org/learn/quick-start/getting-started/setup/#enable-fast-compiles-optional); source edits still require rebuilding and restarting the game.

Run dynamic builds through `cargo dev`, which supplies the DLL search path. For distribution use `cargo build --release --locked` without `--features dev`; that build links Bevy statically. Ordinary `cargo run --locked` also remains available as a static development build. Existing packaged ZIPs predate this migration.

## Play

The existing desktop package contains Windows and Linux x86-64 executables from before this migration and a shared `assets` directory. Keep them together when using that package. Build this checkout with `cargo dev` for Bevy 0.20.1. Windows startup has been observed on the new engine; Linux, macOS and mobile have not been reverified after the upgrade. See the [migration acceptance record](validation/bevy-0.20.1.md), and the [completed follow-up UI checks](validation/pass4-2026-11-25.md).

| Control | Action |
| --- | --- |
| WASD, mouse | Walk and look |
| Space | Jump, swim upward, or skip the opening camera move |
| Left Shift | Toggle crouch/stand; descend during creative flight |
| Hold left mouse | Dig. Tool power and block resilience determine the time in survival |
| Right mouse | Place a block, gather/pour water or magma with a bucket, eat food, or use a crafting table or furnace |
| 1–0, mouse wheel | Select one of ten hotbar slots |
| E | Open/close inventory: personal crafting in survival, categorized 8×4 catalog in creative. Drag stacks and results; right-drag moves one item. Right-click/Shift-click transfers to another open container. Right-use a workbench for the shared 3×3 grid |
| G | Edit a held bow, crossbow or musket. Drag ammo onto its large processing slot; drag the crossbow string fully back to cock it |
| Escape | Close inventory or pause and save |
| F, Space, left Shift | Toggle creative flight, ascend, descend |

The default world starts in survival on a continent with seed 9217. Each mode and seed has its own save. Example invocations from the source checkout follow.

Crafting now uses persistent authoritative containers and all 594 original registered recipes.
The original-program reference covers 6534 matching probes and 2022 container operations;
49 tests pass, including local/TCP contention, furnaces, original drop overrides, demolition, migration and saved materials.
Protocol 8 requires matching new clients and servers. See the
[crafting acceptance and remaining scope](validation/crafting-2026-11-26.md).

```sh
cargo dev
cargo dev -- --creative --flat --seed 42
cargo dev -- --world "/path/to/World" --play
# Keep acceptance-test saves separate from normal user saves.
cargo dev -- --seed 9217 --play --save-dir target/playtest-saves
```

The `--world` command opens a 2.4 world folder containing `Project.xml` and `Regions`. The reader loads stored terrain chunks, climate, block IDs, and block data, and takes the player's starting position from the project. Areas absent from the save use the Rust generator. The authoritative server writes v2 `.server.json` saves beneath the OS user-data directory, or the explicit `--save-dir` directory. Existing port v1 saves migrate into a separate v2 file and remain untouched; remote clients only store resume credentials. On Windows the default is normally `%LOCALAPPDATA%\julyfun\SurvivalcraftBevy\data`. On Linux it is under `$XDG_DATA_HOME` or `~/.local/share`.

Furnaces now run as shared authoritative containers: normal right-use opens the original
layout, server ticks consume fuel and materials, both peers observe progress, and competing
output requests succeed once. Save/reload retains burn time and resets progress as in the original.
The original reference covers 160 scenarios, 50,905 operations, 3624 dye/bleach probes,
2620 capacity values, 420 placements and 240 frames of the original UI fire particles.
Native drag/drop and an independent production-server TCP probe passed.

```powershell
cargo dev -- --verify-furnace
cargo dev -- --furnace-course --open-furnace --save-dir target/furnace-playtest
```

Protocol **8** requires matching clients and servers; old v2 world files remain readable.
Explosion requests are retained but propagation/damage and world-space furnace fire effects
are unfinished. See the [furnace acceptance and remaining work](validation/furnace-2026-11-26.md).

Server mining and fluid destruction now share all original block-drop overrides,
including packed color/variant values, multi-count crop drops and persistent block/leaf RNG.
The original explosion pressure/debris and dynamic postprocessing kernels pass 42 static
and 21 dynamic scene replays, but playable explosion integration is still pending.
See [evidence and scope](validation/explosions-2026-11-26.md) and run
`cargo dev -- --verify-explosions` for the CPU replays and shared-drop authority checks.
Original queue batching also passes 6 scenes / 15 updates. Projectile CPU rules pass
39 scenes / 2225 frames, including all contents entries, collision/stop, water/fire,
queued splash/sizzle audio and original Save/Load resets. Run `cargo dev -- --verify-projectiles`.
These kernels await playable server/client integration; see [scope and evidence](validation/projectiles-2026-11-26.md).

## Import the original content

The installed Windows package was found with `Get-AppxPackage`. To recreate the local assets, run the following from this directory with Python 3 and Rust 1.97.1 or later installed.

```powershell
python -m pip install dnfile Pillow fonttools==4.68.0
$package = Get-AppxPackage -Name 20961CandyRufusGames.Survivalcraft2
python tools/import_content.py (Join-Path $package.InstallLocation Survivalcraft.exe)
cargo dev
```

The importer also accepts an extracted `Game.Content.pak` on Linux or macOS. It produces `assets/imported/catalog.json` with the original name, content type, byte count, and SHA-256 of each decoded entry. It exports textures to PNG, PCM to WAV, music to Ogg, and all 133 rigid models to GLB alongside their original payloads. The GLBs retain bone hierarchy, transforms, mesh parts, positions, normals and texture coordinates. Where a model requires a runtime material or texture override, the original renderer remains the reference.

## Package and code reference

The package identity is `20961CandyRufusGames.Survivalcraft2_2.4.40.8_neutral__c7jxg4av36ap6`. The SHA-256 of `Survivalcraft.exe` is `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`. REA identified `Game.Content.pak` as an embedded resource of 23,761,786 bytes with SHA-256 `b7fda6d3832cad4174fccb4cfb1c01af2ec4b6c60e6655753a374fd88310208f`.

The local `reference/rea` directory holds JSON from the managed artifact and member inspectors in the requested REA checkout. The `reference/Survivalcraft`, `reference/Engine`, and `reference/EntitySystem` directories contain the ILSpy reconstructions. Decompiled names and expressions can differ from the original source. The Rust build uses the imported content and runs independently of these references.

| Rust code | Original reference | Scope |
| --- | --- | --- |
| `noise.rs`, `generation.rs`, `underground.rs`, `decoration.rs`, `brush.rs`, `terrain.rs` | Game.Random, SimplexNoise, TerrainContentsGenerator24, TerrainBrush, TerrainContentsGeneratorFlat | Default continent passes 1–4 match all 624 original snapshots: climate, strata, caves, ores, plants, six tree types, underwater decoration, traps, graves, snow/ice and packed data. Island/flat/custom settings and final spawn selection still need parity work |
| `regions.rs`, `save.rs` | TerrainSerializer23.RegionFileStorage, DecompressChunkData | RGN1 / CHK1 reading, DEFLATE, RLE, and separate port saves |
| `catalog.rs`, `crafting_table.rs`, `inventory_ui.rs` | BlocksData, ComponentCraftingTable, InventorySlotWidget, CraftingRecipesManager | 594 registered recipes, persistent personal/shared materials, shifted/mirrored matches, batch output, remains and message-only recipes; authoritative observed-slot transfers |
| `furnace.rs`, `furnace_ui.rs` | ComponentFurnace, FurnaceWidget, ScreenSpaceFireRenderer | Shared authoritative fuel/material/result/remains, original recipe identity and reload semantics, original placed meshes, layout and UI fire; explosion propagation remains pending |
| `player.rs`, `first_person.rs` | ComponentMiner, ComponentVitalStats, ComponentHealth, ComponentFirstPersonModel | Walking, jumping, swimming, digging, block drops, building, inventory, food, air, fall damage, respawn and first-person display |
| `intro.rs`, `sky.rs`, `wildlife.rs` | ComponentIntro, ComponentIntroShip, SubsystemTimeOfDay, SubsystemSky, ComponentFourLeggedModel | Opening ship, 1,200-second day, clouds, sun, moon, and a small animated herd |

## Remaining differences

Full game parity is unfinished. Major outstanding systems include world-setting variants and broader terrain coverage, plant and animal simulation, combat, electrical circuits, furniture, complete furnace effects, clothing, weather and seasons, enhanced lighting, full multiplayer coverage of future gameplay, and the complete menu and world-management flows. Dynamic held-item states and many placed special blocks still need their full original presentation. Original entities, inventories, player progression, and custom world settings are not fully imported. Several fluid callbacks and simulation lighting remain incomplete. Keep the original game for full save compatibility.

## Verification

```sh
cargo test-dev
# After importing the package, also check its actual recipes.
cargo test-dev -- --include-ignored
python tools/check_terrain_fixtures.py
# Headless, no original installation or graphical window needed.
cargo dev -- --verify-terrain --through-pass 3
# All four passes, exits 0 for all 624 current snapshots.
cargo dev -- --verify-terrain
```

The original six tests cover reference simplex noise samples, chunk RLE and climate ordering, packed block data, boundary edits across eviction, face-adjacent ray hits, installed-game recipes, 624 exact original pass-1/2/3/4 snapshots, and reverse chunk loading. All 624 four-pass snapshots are retained with provenance and SHA-256; all 156 final chunks are independent of loading order. Two fixed brush tables and original block-generation metadata are embedded. Rare feature coverage is counted from the original outputs in [the coverage report](validation/terrain24-coverage.json). See [fixture generation and format](tests/fixtures/terrain24/README.md), the [full per-pass report](validation/terrain24-report-pass4.json), and [Windows acceptance notes](validation/pass4-2026-11-25.md). The existing packaged ZIP predates these changes; build the updated source to play them.

## Authoritative multiplayer

```powershell
# Local ServerApp is automatic for ordinary single-player.
cargo dev -- --seed 9217 --play
# Host and play, or run the dedicated server in a separate terminal.
cargo dev -- --host 0.0.0.0:7777 --seed 9217 --play --save-dir saves/host
cargo dev -- --server 0.0.0.0:7777 --seed 9217 --save-dir saves/server
# Connect using the host IP; each name/save directory retains its resume identity.
cargo dev -- --connect 127.0.0.1:7777 --name Alice --play --save-dir saves/alice
cargo dev -- --verify-multiplayer
```

The server runs the existing rules at 30 Hz and validates ordered intents, reach, target revisions, collisions, ownership and crafting. Clients receive authoritative player and revisioned chunk snapshots; they do not generate missing terrain or write world saves. TCP framing is bounded, same-world writers are locked out, and disconnect/restart restores the server-owned player profile. The 22-test suite includes eleven authority/transport test groups plus all original regression tests. Real TCP and in-process clients, concurrent dig/place/craft, rejection paths, save/reconnect and headless ServerApp shutdown were exercised.

This is the first LAN implementation: no transport encryption, account service, NAT traversal, automatic reconnection or local movement prediction. WAN latency/loss shaping and cross-platform multiplayer remain unverified. See [usage](MULTIPLAYER.zh-CN.md), [acceptance evidence](validation/multiplayer-2026-11-25.md), and [current machine-readable results](validation/multiplayer-report-movement.json).

## Original movement parity

The authoritative land movement now uses the original baseline dimensions, acceleration, backward/air control, drag, jump and smooth-rise collision rules. All **1,410 frames in 17 original-assembly scenarios** match position, velocity and standing state with zero observed error. Local and TCP authority tests climb a one-metre platform; walking alone and jumping at a two-metre wall remain blocked. Save upgrades preserve the feet position, and new saves preserve full body velocity. Network protocol is now 3; both peers need the updated build.

```powershell
cargo dev -- --verify-movement
# Resets a dedicated practice world containing 1m/2m/headroom checks.
cargo dev -- --movement-course --play
```

See [reference provenance](tests/fixtures/movement24/README.md) and [movement acceptance](validation/movement-2026-11-25.md). Crouch, dynamic-body collisions, special-block collision shapes, embedding recovery, fluid dynamics and player stat modifiers remain incomplete.

## Slabs and stairs

All 18 slab/stair materials now use 234 original collision and model variants, including inverted stairs and corners, painted atlas UVs, shape-aware ray selection and face culling. Placement selects upper/lower slabs, merges slabs and orients stairs; the server owns corner transitions and preserves packed state in chunk replicas and saves. Held slabs and stairs also use the original mesh.

The unchanged 17 movement cases plus 27 new shape cases total 4,590 original frames with zero position/velocity error and no standing-value differences. All 5,616 ray cases and 14,580 placement combinations match original method outputs. Local and TCP tests cover walking up two metres without jumping, single-item slab merging, chunk-seam corners and reload. See [acceptance and limits](validation/shapes-2026-11-26.md) and [fixture provenance](tests/fixtures/shapes24/README.md).

```powershell
cargo dev -- --shape-course --play --save-dir target/shapes-course-playtest
cargo dev -- --verify-movement
python tools/check_shape_fixtures.py
```

Static crouching/narrow passages and embedded-body recovery are now covered below. Moving block/mounted bodies, other special blocks, custom palettes and fluid physics remain ongoing work.

## Crouch and static body recovery

Shift toggles the original stance: grounded entry, 0.66 walk-order scaling, a half-height box after factor 0.8, camera easing, ledge guards, low-ceiling forced crouch and embedded-body recovery. Server snapshots and saves preserve stance and crushed time; protocol 3 rejects older clients. Normal v2 saves remain compatible.

All 30 additional original scenarios / 3,390 frames match position, velocity, standing and stance/timer state exactly; maximum eye error is 5.96e-8 metres. The complete movement corpus is 74 scenarios / 7,980 frames. Local and TCP acceptance cover tunnel traversal, forced crouch, exit/stand, camera snapshots, partial-stance saves, ledges and crushing damage. Actual Shift input and a separate external TCP probe were also verified in the graphical host. See [acceptance and current limits](validation/stance-2026-11-26.md).

```powershell
cargo dev -- --verify-stance
cargo dev -- --stance-course --play --save-dir target/stance-course-playtest
python tools/check_stance_fixtures.py
```

Moving blocks and mounts, ice embedding, thermal liquid behaviors, broader player profiles and full creature/health systems still need parity work; basic dynamic bodies are covered below.

## Dynamic bodies

Players, Cows and Horses now share the original two-phase movement/body solver. Entity/component inheritance supplies physical base sizes, masses and movement parameters. Contacts exchange both velocities with the original mass formula; support velocity, body-area registration order and animal body state survive saves. Idle (absent WalkOrder) ground drag is distinct from a zero walking vector. The grazing controller and creature traits/AI remain partial.

The new oracle covers 21 scenes / 2,400 simulation frames / 5,100 body states, including two update orders, unequal masses, chains, support, overlap recovery, walls and high-speed contacts. Position, contact and support state match exactly; maximum velocity error is 5.2e-9. Local/TCP and external input-only probes push players and a Cow; an unchanged roster/input stream continues identically for 90 ticks after reload. See [acceptance and limitations](validation/bodies-2026-11-26.md). The complete movement corpus is now 117 scenes / 14,310 simulation frames.

```powershell
cargo dev -- --verify-bodies
cargo dev -- --body-course --play --save-dir target/body-course-playtest
python tools/check_body_fixtures.py
```

Moving block sets, mounts/parent bodies, external impulses/shaking, liquid thermal behaviors, ice embedding and complete AI/combat remain ongoing.

## Liquid bodies and surfaces

Water/magma buoyancy, immersion timing, directional water controls, jumping and flow now run on the authoritative server. The shared random-flow cache and body immersion state survive saves; water-family plants use the original higher friction and imported metadata. Rendering uses original level/corner heights and top texture directions, UV quantization and triangulation; kelp/seagrass also render their plant faces.

The installed original's 22 scenes / 3,930 frames match position, velocity and immersion exactly. A further 1,013 queries and 512 generated top-surface grids match. Local/TCP tests and an external client verify floating, jumping, diving, resurfacing and identical 90-tick save continuation. All 26 tests pass. See [evidence and remaining scope](validation/fluids-2026-11-26.md).

```powershell
cargo dev -- --verify-fluids
cargo dev -- --fluid-course --play --save-dir target/fluid-course-playtest
python tools/check_fluid_fixtures.py
```

Plain water/magma spreading and mixing are covered below. Flow turn/sway, aquatic SwimOrder, full health and underwater rendering remain pending.

## Runtime liquid propagation

The authoritative server now runs the original ordered two-pass propagation core: water/magma update periods, first-write-wins changes, nearest-fall search, withdrawal, source generation, mixing and top flags. JSON preserves exact float round trips; the simulation clock accumulates the same float dt as physics. In-progress saves retain notification order and loaded chunk boundaries.

19 original scenes / 4,980 ticks yield 683 matching grids (6,761,700 sampled cells), matching queues and slab drop-spawn records. Local/TCP normal placement and observer replication pass, as does identical 100-tick continuation after saving in progress. An external client jumped a 1 m wall, mined a gate normally and received the newly flowing water. See [scope and evidence](validation/spread-2026-11-26.md).

```powershell
cargo dev -- --verify-spread
cargo dev -- --spread-course --play --save-dir target/spread-course-playtest
python tools/check_spread_fixtures.py
```

All 30 current tests pass. Plain fluid propagation is covered; plant/attached-animal callbacks, milking/paint buckets, ignition/thermal effects and full underwater rendering remain pending. Wash drops now become server-owned pickable entities.


## Buckets and item models

Empty, water and magma buckets now use the authoritative miner ray and terrain
callbacks. Their 1,260 original ray samples, 27 use cases, 48 attached-fluid
collision variants and three standalone meshes match. Legal source-only gathering,
water-plant drops, bucket data and original edge/reach behavior are retained.
Local/TCP tests cover observer updates, races, stale input and saved filled buckets;
an independent TCP probe also completed gather/save/pour against the real ServerApp.

The three buckets use original mesh positions, UVs, colors and first-person pose.
Hotbar icons render those meshes to transparent textures and cache them after GPU
readback confirms a completed image. Windows screenshots and scope are in the
[bucket acceptance record](validation/buckets-2026-11-26.md).

```powershell
cargo dev -- --verify-buckets
cargo dev -- --bucket-course --play --save-dir target/bucket-playtest
python tools/check_bucket_fixtures.py
```

Milking, other bucket types and complete first-person animations remain pending.
Dropped items and the subsequent real inventory-slot migration are covered below.


## Independent dropped items

Mining, washing and water-plant harvesting now spawn server-owned pickables.
Original point-body physics, buoyancy, lifetime, attraction and collection timing
match 47 scenes / 3,739 frames, with a further 160 exact spawn RNG states. Local/TCP
acceptance covers normal mining, observer snapshots, single collection, experience,
old saves and identical 90-tick continuation after reload. That stage used protocol **4**;
restart clients and servers together. Server saves remain backward-compatible v2.

Common block/shape/bucket meshes, vegetation billboards and the experience texture
are visible with the original scale/bob/spin rules and client smoothing. An external
TCP client mined wood, observed it fall, walked to collect exactly one and saved.
Windows Vulkan and DX12 screenshots and remaining scope are in the
[pickable acceptance record](validation/pickables-2026-11-26.md).

```powershell
cargo dev -- --verify-pickables
cargo dev -- --pickable-course --play --host 127.0.0.1:64274 --save-dir target/pickable-playtest
python tools/verify_pickable_server.py --address 127.0.0.1:64274
python tools/check_pickable_fixtures.py
```

The dropped-item stage passed 30 tests and the complete multiplayer verifier.
Special drop/projectile behaviors, explosion responses,
splash particles, exact sound parameters and other item-specific meshes remain
unfinished. One Vulkan device-loss run is recorded; the default Vulkan retest and
DX12 passed. To select DX12 for a Windows process, set `$env:WGPU_BACKEND='dx12'`
before `cargo dev`.


## Real inventory slots and tool damage

Inventory now contains 26 server-owned slots, including a 10-slot toolbar (1–9 and
0). Acquisition fills matching stacks before empty slots. Drag stacks, right-drag
one item, hold to enter single-item split mode, and press Q in the world to throw
the selected stack. Worn tools change in the selected slot and break after the
original durability boundary. Craft output capacity is checked before committing.
Earlier aggregate v1/v2 saves migrate, preserving overflow as server pickables.

The inventory stage introduced protocol **5** (current protocol **7**, below),
replacing aggregate snapshots with slots and observed slot move/drop intents.
Old server saves remain readable. Its reference covers 1,036 actual original
inventory operations and 10,500 item-damage samples; the current 38-test suite
and complete multiplayer verifier include these checks.
The pickable oracle now compares all 26 slots in every frame. Native Windows
checks also covered actual drags, swaps, Q drops and the tenth toolbar key.

```powershell
cargo dev -- --verify-inventory
cargo dev -- --inventory-course --play --save-dir target/inventory-playtest
# Independent TCP proof: run this server in a separate terminal first.
cargo dev -- --inventory-course --server 127.0.0.1:7779 --save-dir target/inventory-server-proof
python tools/verify_inventory_server.py --address 127.0.0.1:7779 --save target/inventory-server-proof/survival-inventory-course-42.server.json
python tools/check_inventory_fixtures.py
```

[Inventory evidence](validation/inventory-2026-11-26.md). Specialized inventory
processing, clothing simulation and dynamic item states remain pending.

## Persistent crafting containers

The crafting stage introduced protocol **6**, adding observed cross-container transfers with a checked workbench
identity. The server stores personal 2×2 and shared 3×3 materials, derives the
result, consumes complete batches on withdrawal and enforces remains capacity.
Demolition drops actual materials and remains. Old saves default to empty
personal grids; table state and its deterministic RNG survive save/reload.
Restart clients and servers together when upgrading.

```powershell
cargo dev -- --verify-crafting
cargo dev -- --crafting-course --open-workbench --save-dir target/crafting-playtest
python tools/check_crafting_fixtures.py
```

All 594 original registered recipes, 6534 matching probes and 2022 container
operations match the actual original program. Local/TCP acceptance, an independent
production-server probe and native Windows UI checks passed. XML coordinates and
arrow geometry are imported; fonts, bevels, world-dependent ad-hoc
recipes, furnaces and crafting statistics still need work. See the
[crafting report](validation/crafting-2026-11-26.md). The latest ordinary game was
restarted successfully with default Vulkan and left at its main menu.

## Original creative catalog

Protocol **7** adds observed creative transfers with u16 catalog addresses and
server-owned category/page selection. Creative starts with empty original open
slots and provides all 1596 registered catalog values in original order, including
variants. E opens categories, an 8×4 paged grid and the User slots. Drag into the
toolbar, right-drag to copy one, move a whole open slot, or discard it into the
catalog. The original infinite count is 9999; toolbar and User contents, category
and page persist. The server rejects creative requests in survival.

```powershell
cargo dev -- --verify-creative
python tools/check_creative_fixtures.py
cargo dev -- --creative --flat --seed 42 --play --save-dir target/creative-playtest
```

The actual original program's 2023 operations match, repeat exports are byte-identical,
and 38 tests, local/TCP placement, independent server probes and native Windows
category/page/drag/save checks pass. Default palette tints and per-value top texture
slots are imported; the shared icon atlas now uses its actual 32-pixel cells.
Furniture inventories, custom palettes, dynamic item states and many item
behaviors remain pending. [Evidence and scope](validation/creative-2026-11-26.md).

## Original item drawing

Canonical catalog items now use actual original DrawBlock geometry, textures,
colors and icon projection. The reference covers 258 initialized block classes,
1596 values and 9576 draws, including resting first-person poses and 0.3-size
pickables. Icons are cached by full value, at most 32 per offscreen camera batch;
normal play requests only visible items. Damaged items reuse their undamaged
canonical geometry where available. Creative Q now follows the original behavior:
clear the selected open slot and drop one item.

```powershell
cargo dev -- --verify-item-models
python tools/check_draw_fixtures.py
# Optional complete GPU acceptance; use isolated gameplay saves for interaction tests.
cargo dev -- --creative --flat --seed 42 --play --precache-item-icons --save-dir target/draw-playtest
```

38 tests and strict Clippy pass. All packed geometry fields match retained original
captures, and independent original exports are byte-identical. DX12 and Vulkan
rendered all 1596 icons with nontransparent pixels; their RGBA fingerprints and
coverage match. Native checks covered terrain, weapons, clothing textures, a held
musket and an authoritative single-item Q drop. Dynamic states, other-player
equipment, full animations and exact runtime climate/light rendering remain
unfinished. [Acceptance and scope](validation/draw-2026-11-26.md).


## Environmental temperature and wall thermometers

Protocol **12** adds server-owned thermometer readings, thin original collision boxes, wall-only placement, support removal and saved staggered scheduling. Clients render the four original gauge orientations and integer liquid levels with Bevy PBR.

```powershell
cargo dev -- --verify-thermal
python tools/check_thermal_fixtures.py --compare-other target/thermal-reference-repeat
cargo dev -- --thermal-course --play --save-dir target/thermal-playtest
```

32 original scenes / 192 queries, ordered search queues, 277 altitude points, 481 sky samples, 5608 meter ticks and 84 gauge states match. Independent exports, 69 tests, 28 multiplayer groups, strict Clippy, a production two-client TCP digging probe and native Vulkan checks pass. Live weather/season progression, player body temperature, clothing insulation, dynamic held gauges and electricity remain pending. [Evidence and scope](validation/thermal-2026-11-26.md).
