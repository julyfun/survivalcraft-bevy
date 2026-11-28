# Original player inventory ownership

`inventory-families.json` separately records actual inherited MalePlayer and
FemalePlayer dictionaries from the original DatabaseManager. Both contain
Inventory and CreativeInventory (26 slots each); this is a constraint for future
mode editing, not evidence of a completed switch or source persistence roundtrip.
`tools/export_world_inventory_reference.ps1` uses Windows PowerShell 5.1 and the
same unchanged-assembly bootstrap. Two independent exports are byte-identical.
The original screen replay above remains the historical source gate; live
lifecycle integration and native-window acceptance are reported separately.

