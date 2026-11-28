# Original Chase / model / NPC Miner traces

Source: Survivalcraft 2.4.40.8, Game assembly SHA256 `74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

`pwsh -NoProfile -File tools/export_chase_reference.ps1` calls actual unmodified ComponentChaseBehavior, a single-behavior selector, ComponentFourLeggedModel.Update and ComponentMiner.Hit/AttackBody against a real unarmored player Health component. Twelve contexts, 7,200 frames include day/night, fixed timestep, mode gates, retaliation, timeout, stuck/random movement and removed target. The minimal scene deliberately omits RandomFeedBehavior and other behavior components. Bodies are stationary; impulses accumulate but Body.Update and Health.Update are not run. Path stuck/clear and target existence are explicit source-probe inputs, not production control messages.

`reference.json` and its gzip are the raw source outputs. `manifest.json` hashes the uncompressed file. `cargo dev -- --verify-chase` replays them. Production TCP and native Input/Respawn/Save evidence is kept separately under validation/chase-*.

`tools/export_chase_properties.ps1` exports inherited database profiles, including concrete template textures. REA's unchanged inspector supplies static CIL anchors via `tools/inspect_chase_reference.mjs`; static inspection is separate from runtime proofs.
