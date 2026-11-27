# Survivalcraft 2.4.40.8 material impacts and audio queue

`reference.json(.gz)` executes original SoundMaterials.Load/PlayImpactSound and
SubsystemAudio.PlayRandomSound/CalculateVolume/CalculateDelay: 36,120 sequential
calls across 258 registered values, five loudness levels, seven listener cases
and four seeds. Queued names, volume, pitch, pan, time and both RNG states are
compared exactly. Empty materials and zero loudness remain in the sequences.
The movement helper's deliberate sound-name suppression is restored by the
actual BlocksManager.LoadBlocksData before these calls.

`src/data/material-audio24.json` evaluates the actual virtual GetSoundMaterialName
over all 262,144 packed data values of every registered block (67,633,152 calls),
then reduces exact periods. Furniture uses an empty design registry. Impact and
footstep mappings come from the original database. Original ContentManager is
initialized from the assembly's embedded package, and its actual List order is
exported for each directory; no invented sound tags or sorted substitute lists
are used. Full furniture designs and footstep animation/cadence are separate work.

`pitch.json` records 4,097 actual AudioManager.ToEnginePitch calls, retaining f32
input/output. `stream.json` records 73 actual impact calls at the explicitly
assigned production test-world audio seeds: thirteen glass calls, then painted
wood. These independently check a genuine server restart's clip/pitch continuation.
The five deterministic generated files and properties table were independently
regenerated and compared byte for byte.

`queue-runtime.json(.gz)` executes unmodified SubsystemAudio.Update/PlaySound:
seven traces / 126 frames cover due time, mute, strict audibility, time factor,
fixed-step suppression, future and negative-delay entries. The private original
UpdateCongestion is also called for seven traces / 210 calls, including bursts,
the <= 6 threshold, decay, backward clocks and volume priority. Preserve the
original `realTime - LastPlayedTime >= 0` condition.

Engine.Time reads a real stopwatch. Its offset is controlled; the actual time
read inside the method is taken from LastUpdateTime and used as replay input.
These timestamps are intentionally not byte-repeatable. `queue-manifest.json`
records the captured file hash and counts. Queue probes use deliberately absent
asset names to follow the original AudioManager catch path without device
playback. No method or CIL is replaced, and these queue records are not presented
as original device playback. The native Bevy AudioSink check is separate.

Exporters are `tools/export_material_audio_reference.ps1`,
`tools/export_audio_queue_reference.ps1`, `tools/export_audio_pitch_reference.ps1`
and `tools/export_material_audio_stream.ps1`. Replay:
`cargo dev -- --verify-material-audio`.
