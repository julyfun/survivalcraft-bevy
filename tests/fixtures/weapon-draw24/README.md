# Additional original weapon DrawBlock states

`tools/export_weapon_draw_reference.ps1` calls the ordinary original draw exporter
with an explicit list of 175 noncanonical, legal states: all sixteen bow draw
states with no arrow or six supported arrows, all sixteen crossbow draw states
with no bolt or three supported bolts, and the raised musket hammer. Canonical
191/200/212 remain in the frozen 1,596-model dataset.

All six original drawing modes are captured (1,050 captures). The packed sidecar
contains 700 distinct geometries, 93,472 vertices and 241,236 indices. Tests compare
metadata and each vertex float bit, color and index with the original captures.
Wear and unrelated packed bits resolve to the same geometry; musket load and
bullet bits do not change its original DrawBlock mesh.

Two independent executions produced raw draw SHA-256
`b3f6fe31684b69507c25a2e9bc42cb4cc46504b25a10d37d208f333bf28499fc`.
The manifest contains the authoritative full hashes, including original assembly
and texture identities. Pack with `tools/pack_draw_reference.py --help`; use
`--expected-draws 175` for this sidecar. The default exporter and packer still
expect the original 1,596 canonical models.

These are original generated meshes, not proof of original framebuffer parity or
of working weapon editors, cocking, aiming or firing.
