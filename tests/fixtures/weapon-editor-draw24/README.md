# Original custom weapon editor views

`tools/export_weapon_editor_draw.ps1` runs the unmodified original DrawBlock for
178 legal states (112 bows, 64 crossbows, two musket hammer states). Its projected
capture uses the exact CustomViewMatrix from each original weapon widget and the
identity model offset required by BlockIconWidget.Draw. The square projection is
displayed centered at the minimum extent of the original 226 × 284 icon widget.

The six-mode export has 1,068 captures, 712 distinct geometries, 95,536 vertices
and 245,352 indices. New tests compare every projected vertex float bit, UV,
color and index for all 178 custom views; other modes share the previously
verified ordinary weapon geometry. Existing canonical and weapon data remain
unchanged. This fixture is a separate lossless DB24/2 dataset.

Two independent raw exports and independent packs agree. The raw JSON SHA-256 is
`1d5da9f582fb7a31ca85ebf5283bf3d5a738ad1ee745615b180013f243723824`;
the packed gzip SHA is
`eadb7949a464972abd0a149255dd5c82ec13337b9db6e37cf8aeb74d3c5d33c4`.
Assembly, model and texture identities are in the manifest. No framebuffer or
first-person aiming/firing animation parity is claimed.
