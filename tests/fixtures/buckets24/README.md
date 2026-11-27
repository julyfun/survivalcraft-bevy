# Original bucket and miner-ray oracle

Windows Survivalcraft **2.4.40.8**, executable SHA-256
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
BK24/1 reference SHA-256:
`42228f5f73849ece8a2f82cccd556b0b7e54904a5d3a5a0d1cf42801a9a4ce79`.

```powershell
pwsh -NoProfile -File tools/export_bucket_reference.ps1
pwsh -NoProfile -File tools/export_bucket_reference.ps1 -OutputDirectory target/bucket-reference-repeat
python tools/check_bucket_fixtures.py --compare-other target/bucket-reference-repeat
cargo dev -- --verify-buckets
cargo test-dev -- --include-ignored
```

The exporter executes actual `ComponentMiner.Raycast`, bucket `OnUse`, inventory
methods and `SubsystemTerrain.DestroyCell` callbacks. It does not substitute Rust
equations or modify original method bodies. It creates CPU-only original model
buffers with source tags, then calls the original block initializers and
`BlockMesh` methods. Audio/particle updates and moving-block sets are omitted.
`SettingsManager.CreativeReach` is explicitly set to its original `LoadDefaults`
value, 7.5 m. Survival reach is 5 m.

- 1,260 original rays cover three modes, full blocks, slabs/stairs, water/magma,
  kelp/seagrass, all 16 fluid levels, inside/below/diagonal rays, reach boundaries,
  and exact block-edge face selection.
- 27 uses cover source-only gathering, retained bucket data, water-plant drops,
  pouring into air/water/plants, vertical limits, no hit, and an ordinary blocking
  body without an udder. Gathering can see through nongatherable stone; this
  original behavior is retained. Plant `OnItemHarvested` can replace the requested
  new cell with water, including when pouring magma onto seagrass.
- 48 original collision-box variants cover SeaUrchin/Starfish, six attachment
  faces and four variants. `src/data/fluid-interaction24.json` is derived from
  these original results.
- Three standalone bucket meshes contain 626 vertices and 1,788 indices in
  total. Position, UV, color, lighting face, indices, draw scale, first-person
  pose and icon view come from the original initialized blocks. Their embedded
  rendering table is `src/data/bucket-models24.json`.

The legal active original bucket has max stack 1. Full original inventory slot
layout, milking/udder interaction, milk/paint buckets, moving-block raycasts and
full first-person animation are outside these fixtures. Local/TCP authority and
graphical evidence are recorded separately in
[`validation/buckets-2026-11-26.md`](../../../validation/buckets-2026-11-26.md).
