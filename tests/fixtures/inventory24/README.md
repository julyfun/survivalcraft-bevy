# Original inventory and item damage oracle

Survivalcraft 2.4.40.8, executable SHA-256
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
I24/1 fixture SHA-256:
`b1336a5d602ee31485ffae81647e66bc37ae4f184704cd65bb467f5d7f12003c`.

```powershell
pwsh -NoProfile -File tools/export_inventory_reference.ps1
pwsh -NoProfile -File tools/export_inventory_reference.ps1 -OutputDirectory target/inventory-reference-repeat
python tools/check_inventory_fixtures.py --compare-other target/inventory-reference-repeat
cargo dev -- --verify-inventory
cargo test-dev -- --include-ignored
```

The exporter executes the installed original assembly's `FindAcquireSlotForItem` /
`AcquireItems`, add/remove and the private `InventorySlotWidget.HandleMoveItem` /
`HandleDragDrop` methods. Every operation records all 26 public slot values and
counts, its return value and exceptions. Eight cases contain 1,036 operations;
1,000 mixed operations come from the original `Game.Random(9217)`.

Cases cover matching stacks before empty slots, stack capacity, partial merging,
single-item moves, full swaps, refusal to swap a partial stack, invalid add/remove
indexes, hidden toolbar capacities, buckets, data variants and a full bag. Invalid
original AddSlotItems indexes silently do nothing; occupied/overfull valid slots
throw. Network requests separately reject out-of-range indexes before simulation.

Item-processing behaviors are intentionally empty. Sound I/O is disabled by the
original default zero sound volume. Visibility capacity is set without a player
frame; hiding toolbar slots and its automatic drops are outside this fixture.

There are 10,500 actual GetDamage / SetDamage / BlocksManager.DamageItem samples:
300 contents IDs, seven 18-bit data patterns and five nonnegative damage counts.
Embedded damage metadata additionally records all 1,024 table entries, including
subclass bit masks, preservation, wrap/clamp and destruction-value rules. Boundary
samples cover the original `damage <= Durability` rule. This tests item mutation;
rotting, clothes protection and weapon firing are separate systems.

Assembly and BlocksData/Database hashes are recorded. A repeat export must be byte
identical. REA inspection is recorded in `validation/inventory-rea-evidence.json`;
the full local CIL extraction is `reference/rea/Game.Inventory24.json`.
