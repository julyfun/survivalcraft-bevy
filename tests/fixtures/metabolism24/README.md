# Actual 2.4.40.8 food/stamina and coupled body execution

`export_metabolism_reference.ps1` executes the installed hash-pinned assembly's
unmodified `ComponentVitalStats.UpdateFood` and `UpdateStamina`. It also uses
actual level factor methods, health injury, GUI message/notification queue,
FoodBar.Value/Flash, satiation dictionary and Random. Thirty contexts contain
15,250 frames and 167,750 scalar f32 bit comparisons, including individual
saturating setters, previous locomotion orders, level/clothing feedback, six
modes, disabled mechanics, sleep/sickness/flu flags, water/head thresholds,
starvation, exhaustion, recovery and mode changes. Disease and sleep flags are
controlled dependencies; their full state machines and Eat are not executed.

The deterministic `reference.json`, its gzip and `manifest.json` repeat exactly
in independent processes. `clock-probe.json(.gz)` is deliberately separate:
original RealTime is an unmodified Stopwatch getter, so an initialized start-tick
offset places the real clock near the desired context and a measured before/
after window bounds the actual method call. Actual Sound properties and body
density are checked against the possible source-noise interval. No voice/device
is attached and no original method is patched. These live timing observations
are not claimed byte-reproducible. All observed envelope outputs fall inside the
bounded interval; floating rounding allowance is 1e-6. Captured density windows
are unambiguous. SimplexNoise and device setters have separate original probes
from earlier stages.

`export_metabolism_body_reference.ps1` couples actual level factors → Food →
Stamina → Locomotion.Update → Body.Update in an explicit phase order, using a
shared original body and real previous orders. Nine cases contain 3,841 frames:
walking, shoes, repeated requested jumps, fatigue/recovery, water, low-water
automatic jumps and crouching. HumanModel's actual eye calculation runs with
Bob=0. The Rust numerical replay uses recorded source clock-window midpoints;
all captured body errors are zero within the explicit 3e-5 tolerance, and food,
stamina, factors and RNG also match. Creature locomotion omits player statistics/
GUI hints; this is not the full player controller or full VitalStats.Update.

The production authority replaces the original wall clock with shared server
tick/HZ and persists a dedicated physiology RNG stream. Those are explicit
network adaptations, not a claim that the whole original sleep/disease/Eat RNG
draw order is reproduced. Protocol 22 adds only a read-only player view;
client intents cannot set physiology. Normal native and dedicated TCP routes
start from stamina 1. Controlled low-water/starvation authority fixtures are
created before Runtime owns Core.

See `validation/metabolism-2026-11-28.md` for the evidence, original-load
transients, corrected legacy fixed-context benchmarks and remaining scope.
