# Original liquid fog

Run `pwsh -NoProfile -File tools/export_liquid_fog_reference.ps1` against the
SHA-256-gated Survivalcraft 2.4.40.8 installation. Actual unmodified Sky.Draw
liquid branches produce 3,204 snapshots, 256 original Water color-map entries,
and 28,836 actual CalculateFog distance probes. Colors and every recorded fog
parameter/factor match exactly in Rust.

Climate, sky intensity and real fluid columns are controlled dependencies.
Field-store/getter delegates avoid Sky's unrelated static GPU shader initializer;
no original game method is replaced. Drawing stops at the expected GPU Flush
after calculating liquid fog and queuing its background. Only samples actually
inside the original liquid branch are included. Probes use a nonzero vertical
delta to avoid the original CPU fog integral's horizontal 0/0 case.

Height, humidity, temperature, depth, light, water-family blocks, magma and
FogEnabled=false are covered. This is parameter/CPU algorithm evidence, not
original device pixels. Independent raw JSON, gzip and manifest exports match
byte-for-byte. Native Bevy 3D pixel and production dive checks are in validation.
