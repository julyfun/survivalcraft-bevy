# Original world-item opacity and shader fog policies

`tools/export_world_fog_reference.ps1` executes the SHA-256-gated original
2.4.40.8 SubsystemSky.Draw air branch, SubsystemPickables.Draw and
SubsystemProjectiles.Draw. Actual queued wood-block vertices supply alpha;
execution stops at final GPU Flush, with no replacement game methods. The
terrain, camera and fake texture dimensions are controlled dependencies.

336 scenes vary fog intensity, fog seed, eye height, item distance (including
44/47.5/48/49m) and vertical offsets (including exactly horizontal and 1cm).
550 visible draws have byte-exact alpha; all 72 original pickable range culls
are checked. Another 50 projectile frustum omissions are counted only: the
opacity function does not claim to reproduce original frustum culling.

The original CPU CalculateFog horizontal 0/0 produces NaN and byte alpha zero.
This behavior is preserved for point items. The GPU uses the horizontal
integral limit for stable continuous rasterization, as in the terrain port.
Pickables fade by both fog and their last four meters of visibility (max 48m);
projectiles use fog without the pickable range fade. Fog is sampled at the
stored authoritative position, before visual bob/lift, and changes the queued
premultiplied color/alpha rather than mixing fog RGB in the item shader.

Shader-policy facts come from the original AlphaTested.bin, Highlight.bin and
ModelPsh.txt resources. Particle/terrain fog targets use vertex alpha, while
models use final fragment alpha. Original SubsystemParticles.Draw applies
AlphaTested fog after each particle system queues its geometry. Earlier
particle queue-only fixtures remain valid but do not cover this final pass.
Resource SHA-256 values and Boolean facts are retained without shader text.

Raw JSON, gzip and manifest independently repeat byte-for-byte; see
validation/worldfog24-integrity.json. REA metadata/CIL covers the five actual
Draw methods in validation/world-fog-rea-evidence.json. These are original CPU
and shader-policy evidence, not original GPU captures.
