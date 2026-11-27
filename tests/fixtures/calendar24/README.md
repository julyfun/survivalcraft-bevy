# Original calendar and daylight

`tools/export_calendar_reference.ps1` runs the SHA-256-gated Survivalcraft
2.4.40.8 assembly. It calls actual GameInfo.Update, Seasons.Update/name,
TimeOfDay.Load/getters and Sky.CalculateLightIntensity/UpdateMoonPhase.
Temperature/humidity curves are sampled from a genuinely constructed original
TerrainUpdater, rather than a hand-built expected curve.

513 season samples, 1,890 clock queries, 7,202 updates in six traces and six
before/after-load pairs cover season names, climate rounding, five clock modes,
clock disable/offset, lunar phase, float32 year accumulation across two years,
fixed seasons and pause. Raw JSON, gzip and manifest repeat byte-for-byte;
the manifest records assembly and raw-file hashes.

Controlled Project/clock dependencies and field-access delegates avoid unrelated
Sky GPU initialization. Original calculation methods are not replaced. Long
event traces hold session GameTime at five seconds to exercise the original
periodic predicate while advancing persisted world elapsed time; they exclude
the unrelated telemetry event at session GameTime 600. They do not represent
a full-world simulation or original rendered device pixels.

Day boundaries are cached by original TimeOfDay.Load. Live seasonal progression
does not recalculate them; reloading does. Session GameTime resets on load while
world elapsed time/year persist. Rust preserves both behaviors deliberately.
