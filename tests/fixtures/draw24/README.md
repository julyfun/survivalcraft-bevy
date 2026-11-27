# Original DrawBlock geometry reference

`DB24/2` captures the actual Windows Store **2.4.40.8** drawing methods before
GPU batch flush. All 258 original registered block classes initialize successfully.
Original PNG pixels and all 133 source-tagged model buffers are loaded on CPU;
`DrawBlock`, `BlockMesh`, PNG decoding, lighting tables and icon methods run unchanged.
GPU resources contain their real dimensions/pixels/source tags without allocating a device.

1596 canonical creative values each have six recorded draws (9576 captures):

- UI at unit size, and the actual `BlockIconWidget` icon view/offset/scale/projection.
- Resting first person with the original scale, rotation and offset already applied.
- Third person at unit size, retained for future avatar integration.
- Pickable world size 0.3 with billboard directions −Z and +X.

These produce 6345 distinct geometries after lossless deduplication: 1,093,156
vertices and 2,053,908 indices. Source texture names, f32 positions/UVs, byte RGBA,
indices, billboard dependence and presentation metadata are preserved.

`reference.json.gz` retains the unmodified original JSON capture. The runtime
`src/data/draw-models24.bin.gz` stores little-endian f32/u32/u8 data with deterministic
gzip (mtime 0). `check_draw_fixtures.py` compares every packed field against the
retained original capture. Independent original exports match byte for byte.

- Original JSON SHA-256: `eb58d534b1b7914c2ee9ab0200aed79737b7380c34242957041281bdd76bab23`
- Packed bytes SHA-256: `8a7a3dad9e25c6286b8faf2ae6db3f00ada6b71ce614bcc258d718b74e81b397`
- Runtime gzip SHA-256: `7f3f785606e21773d4227066bd43ce63eb3f5073c50a224311fc21105549de95`

The manifest records all source assembly, model, PNG and initialization hashes.

```powershell
pwsh -File tools/export_draw_reference.ps1
python tools/pack_draw_reference.py target/draw-reference
pwsh -File tools/export_draw_reference.ps1 -OutputDirectory target/draw-reference-repeat
python tools/check_draw_fixtures.py --compare-other target/draw-reference-repeat
cargo dev -- --verify-item-models
```

Default environment: temperature 8, humidity 15, light 15, white global color,
no terrain subsystem/custom palette. Dynamic bow/reload/furniture states outside
the canonical catalog, other-player equipment, full climate/light rendering and
pixel comparison with the original D3D11 screen remain separate work.
