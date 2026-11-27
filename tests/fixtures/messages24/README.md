# Original HUD message queue

`export_messages_reference.ps1` executes unmodified `MessageWidget.DisplayMessage`
and `Update` against real CPU widgets and an injected Engine.Time frame clock.
A placeholder bitmap font avoids GPU layout; this captures text, blink state,
start/duration and actual byte alpha, not glyph geometry or font fidelity.

Seven scenes / 1,267 frames cover blinking, quiet fade, multiline duration caps,
replacement of old quiet messages, the three-message limit, reverse removal and
empty messages. Runtime HUD delivery uses the same queue with real frame time,
including when simulation is paused. Original Pericles glyph rendering remains
separate work; the current Bevy text uses the existing project font.

Repeat with `-OutputDirectory`; the export and its independent repeat are checked
in `validation/messages24-integrity.json`. Rust replay is part of `--verify-vitals`
and the regular unit suite.
