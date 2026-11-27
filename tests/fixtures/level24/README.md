# Original 2.4.40.8 player factors and factor-driven movement

`export_level_reference.ps1` executes the installed, hash-pinned assembly's four
`ComponentLevel.Calculate*Factor` methods: 19,008 crossed contexts plus 738
garment contexts (all 38 garments, empty clothing, two ordered ensembles).
The 78,984 returned factors are compared by f32 bits. Positive infinity in the
resilience column is represented explicitly by JSON null. The original Stamina
setter and sickness/flu getters remain in use. Player class, level, disease
durations and the puke-system reference are initialized fixture dependencies;
the full disease state machines and Level.Update are not being executed.

Another 60 actual `ComponentMiner.CalculateDigTime` calls consume the strength
calculated by the original level component, across four levels and five blocks,
using bare hands, a stone axe and an iron pickaxe. Null means positive infinity.

`export_level_movement_reference.ps1` executes 40 cases / 3,600 frames of the
actual Locomotion.Update → Body.Update methods at 30 Hz. Eight fixed actor
contexts each run a one-metre platform, stationary jump, backward walk, pitched
water walk/jump, and wooden-ladder jump. Original calculated SpeedFactor feeds
locomotion; original initial clothing density is deliberately excluded from
these controlled bodies. The fixture records the finite allocated chunk set.
It excludes player GUI warnings, dynamic neighbors, Level.Update, food/stamina
consumption and disease progression. These fixed contexts are numerical probes,
not a claim that all those player features exist in the game runtime.

No original method is patched. Two independent exporter processes reproduce all
six numerical/manifest files exactly. REA's unmodified managed inspector provides
separate static CIL evidence for eight methods. See the stage report in
`validation/level-2026-11-28.md` for production authority, native input, TCP and
remaining scope.
