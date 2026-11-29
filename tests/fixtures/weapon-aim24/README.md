# Original weapon aiming and launch execution

`reference.json.gz` contains direct calls to unmodified Survivalcraft **2.4.40.8**
`SubsystemBowBlockBehavior.OnAim`, `SubsystemCrossbowBlockBehavior.OnAim`,
`SubsystemMusketBlockBehavior.OnAim` and `SubsystemProjectiles.FireProjectile`.
The exporter is `tools/export_weapon_aim_reference.ps1`.

The 206 traces / 566 frames cover all supported ammunition, empty and partial
loads, draw/wear thresholds, normal and creative inventories, cancellation,
hold/release, strict hammer/timeout/period boundaries, crouching, strength and
inherited velocity, time wrapping, two extra RNG seeds, unused packed bits,
light clearing, breakage, blocked muzzles and musket immersion. The additional
102 launch cases vary owner presence, axes, zero velocity, tip length, fire arrows,
terrain obstruction and a launch ray that starts inside inflated owner bounds.

Captured results include actual inventory/count and tool damage, RNG state,
queued sounds and messages, projectile data and ownership, fire-arrow trail,
first/third-person model orders, `ShowAimingSights` direction/visibility, ranged
attack count, recoil and constructed particle types. Dependencies use real
terrain queries and original inventory components. Eyes, clocks and normalized
rays are declared controlled inputs; model/viewport drawing, audio-device output,
particle simulation and `ComponentPlayer.Update` are not run. Timeout probes
call OnAim directly and intentionally record its returned cancellation request;
they are not full-player input traces. Controlled CreatureSounds has no configured
Moan directory, so actual fatigue-moan variants/playback are outside this gate.
Requested crouch/immersion are checked against their original setters, and the
effective body context and bounds are stored rather than inferred from labels.

Raw JSON SHA-256:
`f1837f3cc6f180648a72901a1f5e6da58bc0550b3fa023d8175048184d9923e4`.
The independent `target/weapon-aim-reference-body-final` and
`target/weapon-aim-reference-body-repeat` exports have identical raw bytes and manifests.
Original executable SHA-256:
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`;
Engine DLL SHA-256:
`785a029edade565db29ad1aa6044cdb04674943c4dfdbf437d7ab2c0e7919fcc`.

`src/weapon_aim.rs` is currently a **cfg(test) source gate**, not a playable
weapon implementation. Runtime wiring and local/TCP/native gameplay acceptance
remain required. Frozen previous fixtures and production weapon/editor behavior
are preserved.
