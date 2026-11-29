# Six original four-bit logic gates

`tools/export_logic_gates_reference.ps1` executes the unmodified Survivalcraft
2.4.40.8 NOT/AND/OR/XOR/NAND/NOR elements and block methods. Assembly/model hashes
are embedded; the raw SHA-256 is in `manifest.json`.

The fixture contains 1,662 calculation cases (all two-input four-bit combinations,
one/zero input and selected three-input cases), 900 placements, 156 rotations,
144 world-model/collision variants, 6,864 original vertices and 3,456 ray queries.
Direct calculation cases use declared connections to real original battery elements.
The zero/one/three-input cases are deliberate method boundaries, distinct from
the legal terrain topology courses.

Six full networks execute the original topology and queue over 720 frames,
including switches, asymmetric analogue levels 13/10, rotation, cutting and
reconnection. Negative-Z cells cross a real adjacent chunk boundary; initialization
asserts that writes exist and the original graph has been constructed. Source
lamp ChangeCell notifications are delivered on the following update.

Both independent final exports (`target/logic-gates-reference-complete-v2` and
`target/logic-gates-reference-repeat-v2`) reproduce the same bytes. Earlier
preflight/prototype outputs remain under `target`; they are not final evidence.
Production embeds only the original geometry. It independently evaluates gate
rules using the shared authoritative event scheduler and existing port tables;
expected network outputs are never production inputs.

Actual local/TCP commands, cold restart, native input and independent server
processes have separate acceptance evidence. No complete electrical-system or
original-framebuffer claim follows from this fixture.
