# Original body temperature and wetness

Run `tools/export_vitals_reference.ps1` with PowerShell 7 against the installed
2.4.40.8 assemblies. No original method bodies are patched. `reference_vitals.ps1`
provides CPU-only dependencies for the actual private `UpdateTemperature` and
`UpdateWetness` methods, real weather and meter calculation, health injury, GUI
messages and delayed notification delegates.

Wetness is evaluated for every one of 94,226 ticks; 26 cases cover water entry,
immersion thresholds, leaving water, rainfall, shelter, snow, dry biomes, ignored
magma, creative mode and all four drying-time bands. Captures retain all early
frames, all notification frames and regular samples of long trajectories.

60 temperature cases / 19,860 frames cover dry/wet naked/fur characters in open,
warm-day, winter, water and magma scenes, across Survival, Challenging and Creative modes.
One-second windows always cross the original one-second hash-offset meter query;
process-specific object hashes are not exported. Eight additional 30 Hz cases /
9,600 frames initialize the cache through one actual one-second update, then run
the original method at 30 Hz in static scenes. Requery phase cannot change the
constant cached environment; the full fractional temperature integration,
notifications, injury, bar and blackout updates are still executed. Query scheduling
in a changing complete original world remains outside this capture.

Atlas subtextures are CPU placeholder objects used to identify which original
temperature image was selected; there is no claim of GPU pixel equivalence.
Audio output is disabled through SoundsVolume=0; actual moan timing/RNG remains.
The real health injury method uses a non-player creature dependency, excluding
unrelated player-stat persistence. The harness clears prior GUI messages before
each frame so captures describe emitted events, not global UI message lifetime.
Engine delayed delegates are drained at a deterministic fixture clock, in the
same ordering/removal scheme as Time.BeforeFrame. No original function is replaced.

Repeat to another directory with `-OutputDirectory`, then run
`python tools/check_vitals_fixtures.py --compare-other DIRECTORY`.
`cargo dev -- --verify-vitals` replays the source capture and production authority tests.
