# Original dual inventory persistence and selection

Run `tools/export_inventory_modes_reference.ps1` with Windows PowerShell 5.1.
Unchanged Survivalcraft 2.4.40.8 assemblies execute ComponentMiner.Load, both
inventory Load/Save methods and twelve paired ValuesDictionary roundtrips.
Six additional controlled NPC selections exercise the no-ComponentPlayer branch.

The supplied project/subsystem references isolate component persistence. An
explicitly empty AirBlock creative registry avoids unrelated content/model IO;
the canonical creative catalog is separately executed in creative24. These are
component/dictionary roundtrips, not original world-file IO, full entity startup,
or permission to change a Cruel world's mode. No methods are patched.

The two inventories retain their own slots and selected index. Creative also
retains its category/page. Only Creative with a player selects the creative
component; all other modes and controlled NPC cases select the normal component.
Two independent exports are byte-identical; the manifest fixes the exact bytes.
