# Inventory item processing, Survivalcraft 2.4.40.8

Run `tools/export_item_processing_reference.ps1` in PowerShell 7. The exporter
loads the original managed assemblies, initializes 258 block classes and 594
recipes, then executes the original methods. It does not reproduce their formulas
in a second implementation. `manifest.json` hashes the decompressed JSON.

The fixture contains 2,166 process-capacity probes and 8,664 actual processing
calls, 34 widget scenarios / 98 frames, four edge cases, and two six-frame native
acceptance courses. It uses actual inventory/creative/table/chest/furnace classes
and the private `InventorySlotWidget.HandleDragDrop` / `HandleMoveItem` methods.
Controlled project/subsystem fields provide the three registered weapon handlers;
other block handlers are empty. This is not full entity loading, OS input, aiming,
weapon-editor execution, or firing. Creative inventory has 26 writable slots and
one catalog slot only in the explicit catalog scenarios; catalog ordering is not
measured by this fixture.

Two independent final exports had decompressed SHA-256
`a9f00e6b47a73145139372aa07f86d6cb2c4581a1e9024160bddf77548020d06`.
REA method hashes and assembly identity are recorded separately in
`validation/item-processing-rea-evidence.json`.

Source behavior is deliberately distinguished from server transaction policy:
three invalid receiving slots cause the original to consume an arrow and then
throw `Cannot add slot items.` The authoritative implementation rejects before
consuming anything. A virtual four-arrow crafting output whose one-item removal
rounds down to zero remains an original successful no-op. Native courses prepare
wear and an already-cocked crossbow before Runtime; later writes use ordinary
commands only.
