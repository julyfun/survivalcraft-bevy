# Original water/magma propagation oracle

FS24/1 targets Windows Survivalcraft 2.4.40.8. Executable SHA-256:
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

```powershell
pwsh -NoProfile -File tools/export_spread_reference.ps1
pwsh -NoProfile -File tools/export_spread_reference.ps1 -OutputDirectory target/spread-reference-repeat
python tools/check_spread_fixtures.py --compare-other target/spread-reference-repeat
cargo dev -- --verify-spread
cargo test-dev -- --include-ignored
```

The exporter invokes actual `SubsystemTerrain.ChangeCell`, `DestroyCell`,
`ProcessModifiedCells`, `SubsystemWaterBlockBehavior.Update` and
`SubsystemMagmaBlockBehavior.Update`. Original fluid callbacks, `SpreadFluid`,
`FlowTo`, `LevelAtNearestFall` and first-write-wins queues execute unmodified.
The C# bridge only reads cells into a byte array. No expected propagation rule
is reimplemented by the exporter.

19 scenes, 4980 simulation ticks, 683 sampled grids and 6,761,700 compared packed
cells. Each little-endian grid is stored as gzip/base64 in z/x/y order, bounds
inclusive. Ordered water/magma pending coordinates and initial drop spawn records
are also compared. The original uses float dt = 1/30; GameTime accumulates that
same float converted to double, as its SubsystemTime does. The Rust JSON parser
uses float_roundtrip to preserve the exact clock on load.

Scenes include flat sources, falling columns, removal and withdrawal, two/three
water sources, magma without new source generation, nearest/equal falls, a wall
and washable slab, both vertical mixing directions, side mixing, negative and
positive chunk boundaries, an orphan level, weak falling water and a later
opened wall. Original water produces granite (3) in magma; magma produces basalt
(67) in water. Blocker metadata comes from actual original block instances.

Both fresh original exports are byte-identical. Raw reference SHA-256:
`a36f842ed54054b0f6942467ad9fb3d2171996a8f7cf8ef992b6eee1534c536d`.
The compatibility compiler warning CS1701 is suppressed as a warning when compiling
the read-only bridge against the installed older CLR assembly; no original IL
is changed.

Scope: water then magma is an explicit deterministic update order. Only plain
water/magma behavior callbacks are registered; non-fluid behaviors, water-family
plant/attached-animal callbacks, fire/thermal effects, light updates and particle
allocation are outside this corpus. Empty view/listener lists omit presentation
I/O. Pickables are spawned by original DestroyCell, but their motion and pickup
are not simulated here. The Rust game retains wash-drop spawn records in its
server save while the independent pickable subsystem remains pending.

```powershell
cargo dev -- --spread-course --host 127.0.0.1:7779 --play --save-dir target/spread-visible
python tools/verify_spread_server.py --address 127.0.0.1:7779 --output validation/spread-tcp-visible.json --linger 60
```

The isolated course resets its own save and has water/magma falls plus a gated
channel. The external client crosses a 1 m wall with ordinary jump input, mines
the granite gate using normal observed target data and receives water entering
the formerly empty channel. It cannot submit cells, fluid levels or positions.
