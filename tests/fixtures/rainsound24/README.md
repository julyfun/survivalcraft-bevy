# Original rain listener scan and sound envelope

`tools/export_rain_sound_reference.ps1` invokes the SHA-256-gated original
Survivalcraft 2.4.40.8 weather update, Audio.CalculateVolume and Sound volume,
play and pause methods. A real Sound object has an initialized lock and a null
native voice; no original method is patched and no device playback is claimed.
Assemblies and raw JSON hashes are recorded in manifest.json.

Ten cases / 2,400 frames cover open terrain, roof, roof edge, dry climate,
snow, reduced intensity, moving/two listeners, settings changes and fade.
The original 15x15 scan normalizer is 31.20089340209961; scan scheduling,
height attenuation, volume smoothing and settings-dependent threshold are
replayed by src/rain_sound.rs with zero differences.

Raw JSON, gzip and manifest match an independent repeat byte-for-byte;
see validation/rainsound24-integrity.json. This fixture isolates precipitation
and audio calculations; it does not establish lightning or physical speaker
output parity. Production Bevy sink checks are documented separately.
