# Original melee and hit-value samples

Target: unmodified Windows Store Survivalcraft 2.4.40.8. REA method identities
and CIL hashes are in `validation/combat-rea-evidence.json`.

Re-export each family in a fresh PowerShell process:

```powershell
pwsh -File tools/export_combat_properties.ps1
pwsh -File tools/export_combat_reference.ps1
pwsh -File tools/export_hit_values_reference.ps1
```

The property export calls both registered melee getters across 262,144 values
for each of 258 blocks (135,266,304 calls); all extracted periods are one. It
also reads 63 inherited entity profiles. These are extraction counts, not that
many Rust execution comparisons. Generic Cow/Horse templates have empty names;
concrete skin variants carry the original names.

`reference.json` contains 12 contexts and 1,328 calls/frames of actual original
Miner.Update/Hit/AttackBody and Health.Injure. Contexts fix target body state;
they do not integrate its motion. They include the strict double cooldown,
stationary-speed boundary, real tool IDs 124/125/37, creative, friendly-fire,
NPC, invulnerability and zero-power cases. The insufficient-level guard uses a
synthetic level-zero PlayerData; this is not a normally reachable player level.
Random seeds and constructor counter 123 are declared reproducibility inputs.
Actual TCP body integration is tested separately.

`hit-values.json` calls the original particle constructor/Simulate/Draw and
FontBatch3D.QueueText using the original Pericles18 font and a real offscreen
D3D11 WARP device. Seven contexts contain 280 frames and 1,488 queued vertices,
including dt/TTL boundaries and camera distance. This checks original geometry
and particle math, not an original framebuffer comparison. The atlas and font
metrics are decoded without rerasterization by `tools/import_font.py`.

The five JSON files were independently re-exported byte for byte; hashes are
in `validation/combat-reference-reproduction-report.json`. To run the Rust
comparisons, use `cargo test-dev combat` and `--verify-combat`.
