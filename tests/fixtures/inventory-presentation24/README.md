# Original inventory presentation evidence

Source: unmodified Survivalcraft 2.4.40.8, Game SHA-256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71` and Engine SHA-256 recorded in `validation/inventory-presentation-rea-evidence.json`.

`pwsh -NoProfile -File tools/export_inventory_presentation_reference.ps1` loads actual Pericles fonts using the original content reader on a real offscreen D3D11 WARP device, then invokes FontBatch2D.MeasureText/QueueText. Two fonts, 190 glyph probes and 714 text/scale/anchor cases cover newlines, CR, zero-width spaces, nonbreaking spaces, tie-to-even pixel snapping and fractional scales. The fixture includes actual queued vertices/indices.

Five original draw queues capture rounded BevelledRectangleWidget panel, slot, hot slot, fuel grate and FlatBatch2D drag-target rings/disc. `src/data/inventory-skin24.json` is those imported queues. The Bevy adapter rasterizes their triangles with four samples and draws lines after triangles; its AA framebuffer is an explicit renderer adaptation, not an original pixel-equality claim.

`python tools/import_inventory_fonts.py --check` reimports font metadata and exact decoded alpha RLE from the pinned content. English bitmap text keeps the original geometry; localized Unicode labels use the separately licensed Noto font. `cargo dev -- --verify-inventory-presentation` compares source geometry. Independent reexport is byte-identical including gzip/manifest; see `validation/inventory-presentation-repeat-report.json`.

REA's unchanged inspector provides 37 static method anchors across two modules via `tools/inspect_inventory_presentation_reference.mjs`. Runtime font probes, static anchors, native UI captures and gameplay authority acceptance remain separate kinds of evidence. This fixture does not establish complete UI, hotbar capacity, responsive scaling, storage or crafting parity.
