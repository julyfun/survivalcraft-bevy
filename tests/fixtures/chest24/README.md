# Original chest behavior

Source: unmodified Survivalcraft 2.4.40.8, executable SHA-256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

`pwsh -NoProfile -File tools/export_chest_reference.ps1` invokes actual ComponentChest/base Load, Save, Add/Remove/Acquire, private InventorySlotWidget transfer methods, DropAllItems, SubsystemChestBlockBehavior.OnHitByProjectile and ChestBlock placement/face-texture methods. Four contexts contain 628 operations, 108 placements and 42 face queries. Source template inheritance supplies SlotsCount=16. Minimal entity/subsystem contexts supply empty item-processing behaviors, explicit seed 42, one listener, a block entity and actual queued pickables/audio; no physical game input or production gameplay is claimed by these source contexts.

`handled_blocks=[45]` and an empty declared Behaviors string are actual source properties: implicit subsystem registration must dispatch projectiles too. `source-project.xml` wraps the actual inherited component Save and ValuesDictionary.Save outputs, including an emptied slot omitted from the source save. The outer Project/Entity wrapper is explicit probe context. The fixture verifies the sparse component import schema, not complete original-world migration.

Three files were independently reexported byte-identically. `tools/inspect_chest_reference.mjs` runs REA's unchanged managed inspector: 25 source method/getter anchors, including HandledBlocks, without truncation. Runtime replay is `cargo dev -- --verify-chest`; TCP/window-event/GPU evidence is recorded separately under validation/chest-*.

Own server saves use a versioned, fixed-size slot representation plus stable identity and deterministic per-container RNG. Empty raw slot values reset on reload as the source sparse save does. Persisting RNG/identity, fixed command ordering and server-side observed-slot checks are explicit networking adaptations.
