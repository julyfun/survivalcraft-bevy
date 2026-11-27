# Original screen overlays

Regenerate with `pwsh -NoProfile -File tools/export_overlays_reference.ps1`.
The installed reference executable is SHA-256 gated to Survivalcraft 2.4.40.8.
63 ice calls capture 25,104 actual queued vertices plus indices, cached jitter
grid, seed-zero RNG state and colors, including an extremely narrow viewport
whose one-column grid produces no frost triangles in the original. Ten blackout calls capture actual four-fan
vertices and byte colors. Repeated sizes cover grid caching and resizing.

The private original drawing methods run unmodified. CPU-only execution stops
at the expected GPU flush exception, after queuing geometry; the exporter checks
the exception stack contains Flush. Controlled identity projection and cached
light avoid device/world lighting dependencies. This is original geometry and
color evidence, not original GPU pixel evidence or a VR implementation.
