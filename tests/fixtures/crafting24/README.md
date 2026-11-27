# Original crafting reference (2.4.40.8)

`CT24/1` records actual original `CraftingRecipesManager`, `ComponentCraftingTable`,
`ComponentInventoryBase` and `InventorySlotWidget` calls. Rust does not generate the expectations.

- 594 registered recipes: 255 XML recipes and 339 block-generated recipes, in original manager order.
- 6534 matching probes cover translated/mirrored/cropped grids and heat/level thresholds.
- 9 container cases, 2022 operations, including two seeded 1000-operation streams.
- Every operation records all 26 bag slots and 6/11 table slots, return/error,
  dropped items, velocity and RNG state. Cases include batch rounding, partial
  output capacity, blocked remains, read-only output/remains, swaps, single-item
  transfers, merge-only quick moves, withdrawal and demolition drops.

`manifest.json` records source assembly/XML/model hashes and the fixture SHA-256:
`0d5ae55792570732f8dca448c4283fda2567a2cd3a55f2cfc883063616947fa6`.
Two independent exports were byte-identical.

```powershell
pwsh -File tools/export_crafting_reference.ps1
pwsh -File tools/export_crafting_reference.ps1 -OutputDirectory target/crafting-reference-repeat
python tools/check_crafting_fixtures.py --compare-other target/crafting-reference-repeat
cargo dev -- --verify-crafting
```

The CPU caller initializes the original database, egg and clothing registrations,
and recipe manager. Package assembly discovery is replaced with explicitly loaded
assemblies, CPU model data and texture placeholders; no crafting method is patched.
Table tests omit player-stat components and use level 1; direct matching probes
also test heat and level requirements. World-dependent ad-hoc recipes, furniture,
furnace simulation and `PlayerStats.ItemsCrafted` are outside this fixture.

`tools/export_crafting_ui_reference.ps1` separately records packaged widget XML
coordinates and actual `ArrowLineWidget.ParsePoints` triangles in
`src/data/crafting-ui24.json` (`CU24/1`). This is layout/geometry evidence, not
pixel parity for fonts, bevels or item models.
