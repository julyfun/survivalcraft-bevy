# Original precipitation and fog schedules

`tools/export_weather_reference.ps1` invokes the SHA-256-gated Survivalcraft
2.4.40.8 UpdatePrecipitation/UpdateFog methods, actual manual start/end methods,
real seeded Game.Random and real packed-terrain GetPrecipitationShaftInfo.
28 cases / 13,200 updates, 270 manual-control frames and 1,944 column queries
cover all four seasons, normal/hard starts, seeds 1/42/9217, gradual ramps,
weather disable/re-enable, humidity, temperature, altitude and rain/snow choice.

Two real Save -> Load probes verify persisted fields before deliberately
stopping at missing Audio/Rain resource initialization. Original Save uses
WeatherIntensity while Load reads PrecipitationIntensity: loaded precipitation
is zero, while fog intensity/progress persist. This partial Load is not a claim
that original audio/device initialization was executed.

The scheduler's real-time listener-scan clock is paused. An inert real Sound
with no source voice accepts the original sound-volume code. No original game
method is replaced. Lightning sampling, terrain freeze/thaw, secondary splashes,
rain audio and rendered outdoor fog are separate unfinished scopes.

Raw JSON, gzip and manifest repeat byte-for-byte. Server RNG persistence and
separation from client rendering randomness are extensions for authoritative
multiplayer; original scheduling formulas, random draw order inside the two
captured methods and original precipitation load reset are retained.
