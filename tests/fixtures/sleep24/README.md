# Original sleep and fatigue execution

`tools/export_sleep_reference.ps1` executes unchanged Survivalcraft 2.4.40.8
Sleep component methods, VitalStats.UpdateSleep, SubsystemTime.NextFrame and
PlayerData's no-intro respawn search. Actual terrain rays, GUI messages, queued
sounds, RNG, delayed callbacks, statistics and Sleep Save/Load are observed.

The project supplies explicit body, health, wetness, clock, logical input and
dialog dependencies. The chosen stable same-order group calls VitalStats before
Sleep. Attacked cases invoke the actual delegate installed by Sleep.Load;
VitalStats.Load's separate attack hook is not installed in this controlled probe.
This is not execution of the full source update scheduler, world-file IO,
renderer, audio device or physical input. Death-context traces explicitly call
the private UpdateSleep method and do not imply full VitalStats.Update runs dead.

The fixture includes 24 traces / 25,100 frames, 43 terrain eligibility cases,
1,024 actual SleepSuitability fields, twelve strict time boundaries, ten
next-frame policy cases, and six no-intro spawn searches. Torch.Initialize uses
original model bytes in source-tagged CPU buffers; five collision variants and
270 original rays are included to prevent a torch counting as a solid roof.

Two independent exports have identical JSON, gzip and manifest bytes. The
manifest hashes decompressed original output; assembly and input asset hashes
are embedded. The runtime torch collision table is a direct projection. Sleep,
fatigue, time-policy and spawn models are currently test-only pending full
authoritative runtime integration.
