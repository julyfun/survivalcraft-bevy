# Original sickness and physiology audio

Unmodified Survivalcraft 2.4.40.8. The executable SHA-256 is
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
Each export records its loaded assembly hashes. `manifest.json` binds both
fixtures to an independent repeat with identical bytes.

`tools/export_sickness_reference.ps1` executes the actual ComponentSickness
Update, Nausea and StartSickness methods, queued SubsystemTime callbacks, real
health and PlayerStats, GUI messages and creature voice random streams. Sixteen
traces contain 9,605 frames, including cure, mode/mechanics changes, sleeping,
death, low health, repeated starts, long cooldowns and boundary times. It also
executes actual PukeParticleSystem.Simulate to observe duration/IsStopped and
actual entity Save/Load to check SicknessDuration-only persistence. The probe
explicitly advances Update, queued delegates and particle simulation; it does
not reproduce the original entire scheduler or render puke geometry. Body,
eye, pitch and clock are controlled scene inputs. Particle object hashes and
emission randomness are not parity assertions. Load requires actual GameInfo,
Time, Particles and Terrain subsystems; no source method is patched.

`tools/export_feeding_audio_reference.ps1` initializes actual ContentManager,
retains the real directory order, and calls SubsystemAudio.PlayRandomSound
for HumanEat, MaleMoan and MalePuke at five listener distances each. Fifteen
cases observe the actual queue, attenuation and shared clip RNG with explicit
zero delay. It does not update a desktop audio device. Runtime audio and real
AudioSink acceptance are recorded separately.

REA's unmodified managed inspector provides 179 complete method anchors in
`validation/sickness-rea-evidence.json`, including overlay drawing, processing
target rings, sound overloads, callbacks and save/load. CIL coverage and scalar
execution do not by themselves prove native UI or multiplayer behavior.

Production domain code is device-independent. The existing logical
ClothingMove request remains a protocol adapter; neither domain module knows
its UI cell addresses, screen coordinates, translated text or input devices.
Only disease duration is an entity sickness save field. Puke lifetime, visual
greenout, callbacks, camera order and cooldowns reset on load as in the source.
Statistics and the existing metabolism/audio random streams persist separately.

This phase does not implement sleeping, food spoilage, animal feeding,
rendered puke particles, or a mobile/touch interface. See
`validation/feeding-2026-11-29.md` for production evidence and limitations.
