# Original water-crossing overlay

Regenerate with `pwsh -NoProfile -File tools/export_splash_reference.ps1`.
The installed executable is gated to Survivalcraft 2.4.40.8. Seven actual
ComponentScreenOverlays.Update/Draw sequences cover dry, enter, exit, reentry,
paused game clock, camera yaw/pitch/roll and portrait view: 1,267 frames and
6,852 queued vertices. Positions, UVs, byte colors, underwater flag and crossing
time are compared exactly, including Matrix.Decompose/Quaternion angle math.

The original methods are unmodified. Dependency fields on a blank SubsystemSky
are stored with emitted field-store delegates to avoid its GPU-only static shader
initializer (same approach as the thermal exporter). Drawing stops at the expected
GPU Flush exception after actual primitive queuing. The fixture does not claim
an original GPU image or device blending result.

432 eye-depth samples execute actual SubsystemSky.Draw/GetSurfaceHeight for all
six fluid block IDs at multiple levels and cell/surface boundaries. Before each
sample both depth properties are set to NaN and checked afterwards, proving
the original calculation ran. The later air/fog branch may abort for missing
world dependencies; only depth results are claimed, not fog or sky colors.
Independent exports repeat byte-for-byte; the manifest records assembly/content
hashes and counts.
