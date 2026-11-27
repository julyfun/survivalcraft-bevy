# Environmental temperature and thermometers, 2.4.40.8

These fixtures execute the installed original assemblies. The executable SHA-256 is
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.
No original method body is replaced or patched.

- `reference.json(.gz)`: 32 scenes / 192 actual `CalculateTemperature` calls,
  including all 123780 ordered queue entries. Covers open sky/day/night/rain/snow,
  desert dryness, water/ice, closed rooms, heat sources, transparent/opaque screens,
  open/closed doors, the search cap, missing/not-ready chunks and vertical bounds.
  All 1024 registered block heat/blocker flags and original door collision variants
  are recorded. Another 277 calls test height adjustment; 481 calls test the default
  MidSummer sky light over two days using real TimeOfDay and CalculateLightIntensity.
  A generated instance-field setter injects the sky's time dependency, and a bound
  delegate calls the unmodified method, avoiding unrelated static GPU shader setup.
- `meters.json(.gz)`: original Load, terrain callbacks, Update, support destruction
  and chunk discard for 0/1/2/3/4/5/8/17 gauges: 5608 ticks / 1184 snapshots.
  Includes integer scheduling division, copied removed points, reinserted dictionary
  slots, changed mounting direction, delayed recomputation and exhausted empty lists.
- `geometry.json(.gz)`: original Initialize, GetCustomCollisionBoxes, placement and
  GenerateTerrainVertices for four directions × 21 integer liquid levels. Original
  model positions, triangle order, quantized UV and byte RGBA are retained (76 vertices,
  270 indices per state). Real lighting tables use brightness .5 and explicit light 15.
  Six placement faces show the original rejection of floor/ceiling mounting.
  Electricity is absent from this fixture, so wire geometry is excluded.

Every JSON is hash-bound, matches its GZip, and repeats byte for byte in independent
processes. Embedded runtime properties and gauge assets are checked against these files.

```powershell
pwsh -File tools/export_thermal_reference.ps1
pwsh -File tools/export_meters_reference.ps1
pwsh -File tools/export_thermometer_reference.ps1
pwsh -File tools/export_thermal_reference.ps1 -OutputDirectory target/thermal-reference-repeat
pwsh -File tools/export_meters_reference.ps1 -OutputDirectory target/thermal-reference-repeat
pwsh -File tools/export_thermometer_reference.ps1 -OutputDirectory target/thermal-reference-repeat
python tools/check_thermal_fixtures.py --compare-other target/thermal-reference-repeat
cargo dev -- --verify-thermal
cargo dev -- --thermal-course --play --save-dir target/thermal-playtest
```

Kernel agreement is conditional on the supplied climate, time, terrain and insulation.
The live server currently supplies default MidSummer, clear weather and loaded terrain.
Weather/season progression, player body temperature and clothing insulation, held dynamic
temperature, electricity and original terrain light propagation remain separate work.
Gauge presentation uses the approved Bevy PBR lighting.
