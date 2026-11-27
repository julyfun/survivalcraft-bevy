# Original slab and stair reference

Target: installed Windows Survivalcraft 2.4.40.8. Executable SHA-256 is
`74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71`.

```powershell
pwsh -NoProfile -File tools/export_movement_reference.ps1 -Shapes
python tools/check_shape_fixtures.py --pack
pwsh -NoProfile -File tools/export_movement_reference.ps1 -Shapes -OutputDirectory target/shapes-reference-repeat
python tools/check_shape_fixtures.py --compare-other target/shapes-reference-repeat
```

`reference_shapes.ps1` reads the original Slab/Stairs model bytes with the original
ModelDataContentReader. It recreates Model.Initialize's bone/mesh hierarchy and
source-tagged vertex/index buffers without allocating GPU resources. Original
SlabBlock.Initialize, StairsBlock.Initialize, BlockMesh methods, collision/face
queries, Raycast, placement and corner behavior execute without IL patches.
BlocksData supplies the actual material properties. Models and assembly hashes
are retained. Empty behavior callbacks isolate corner transitions from unrelated
world systems; original ChangeCell and neighborhood downgrade still execute.

`shapes.json` (S24/1) contains all 18 registered derived block types, 234 shapes,
their collision boxes, model vertices, atlas UVs, painted UVs, triangle indices,
face transparency, default palette and 15,000 original corner transitions.
Transition index is `current_variant * 625 + front_variant * 25 + back_variant`;
24 denotes an absent/non-stair neighbor. There are 832 changing transitions.
Original formed corners persist when the neighbor is removed; this is intentional.

It also contains 5,616 original ray queries (576 miss through empty portions) and
14,580 original placement results. Queries cover all six sides, quarter-cell
sampling, upper/lower slabs, paint, merging, different view rotations and inverted
stairs. `manifest.json` pins both raw shape and movement file hashes.

`reference.json` retains 27 original NormalMovement/ComponentBody.Update traces:
lower/upper slabs, all 24 stair variants, and a continuous two-metre staircase.
There are 3,180 frames at 30 Hz. These are additional to the unchanged 17 cases /
1,410 frames in movement24. Only two representative materials are used in these
movement traces; all 18 materials have original geometry and interaction samples.

The checker creates two deterministic gzip subsets: runtime geometry and corner
tables in `src/data/block-shapes24.json.gz`, and interaction expectations in
`interactions.json.gz`. It verifies their complete decoded contents against the
raw export. The application still performs its own movement, ray and placement
operations; original assemblies are unnecessary at runtime.

Current scope excludes crouching, moving bodies, doors/fences/furniture and other
special blocks, full lighting, custom world palettes and runtime fluids. The
generated gallery is isolated from ordinary saves:

```powershell
cargo dev -- --shape-course --play --save-dir target/shapes-course-playtest
cargo dev -- --verify-movement
```
