# Original creative inventory reference

`CI24/1` records actual original `ComponentCreativeInventory.Load`, slot methods,
and private `InventorySlotWidget.HandleMoveItem` / `HandleDragDrop`, called from
Windows Store Survivalcraft **2.4.40.8** with no GPU. No inventory method is patched.

- 1596 original catalog values in stable `DisplayOrder`, including data bits.
- Names, categories and top-face texture slots come from original block methods.
- Paintable/default fabric tints come from actual `GetPaintColor`, carpet color
  decoding and `SubsystemPalette` methods with the original default palette.
- 26 original open slots; nonempty creative slots report 9999 items. Nonduplicable
  contents are 186 and 188. Category order is the original manager's 14 categories
  followed by Furniture and User; User addresses open slots 10–25.
- 2023 inventory operations include seeded mixed moves, single/all drags, catalog
  disposal, capacity, zero-count adds/removes and nonduplicable removal. All 26
  open slots and return/error values are recorded after each operation.

`reference.json` SHA-256:
`f78527aff6e2bd910dc806075e497ad4db4f7a06b70e20c92cfc9408b421cd57`.
`src/data/creative24.json` SHA-256:
`bdf92a403380d54568b669dedfac500c9f19eefd19a2c68f1932ddfda4517145`.
The manifest also records the exact original assembly/XML/model hashes.

```powershell
pwsh -File tools/export_creative_reference.ps1
pwsh -File tools/export_creative_reference.ps1 -OutputDirectory target/creative-reference-repeat
python tools/check_creative_fixtures.py --compare-other target/creative-reference-repeat
cargo dev -- --verify-creative
```

Independent repeat exports match byte for byte. CPU database, egg and clothing
initialization uses the same helper as crafting. Behavior lists are empty during
widget tests: dedicated machine/item processing callbacks are excluded. Furniture
subsystem inventory, custom world palettes, original widget rendering and all
specialized item meshes are separate work; imported catalog metadata does not
establish that every selected item's gameplay behavior has been implemented.
