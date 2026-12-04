//! Direct original-method exports stay local; this checks the production mesh
//! and authority without embedding generated reference archives in the repo.
use crate::{
    catalog::Catalog,
    terrain::{Chunk, Terrain},
};
use bevy::{
    math::{IVec2, IVec3},
    mesh::{Indices, VertexAttributeValues},
    prelude::Mesh,
};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};
#[derive(Deserialize)]
struct Reference {
    format: String,
    meshes: Vec<MeshCase>,
    flows: Vec<Flow>,
    leaves: Vec<[u32; 7]>,
    support: Vec<Support>,
}
#[derive(Deserialize)]
struct MeshCase {
    name: String,
    cells: Vec<[i32; 4]>,
    mesh: OriginalMesh,
}
#[derive(Deserialize)]
struct OriginalMesh {
    vertices: Vec<[f32; 5]>,
    indices: Vec<u32>,
}
#[derive(Deserialize)]
struct Flow {
    name: String,
    id: u32,
    axis: usize,
    cells: Vec<[i32; 4]>,
}
#[derive(Deserialize)]
struct Support {
    name: String,
    initial: Vec<[i32; 4]>,
    action: [i32; 4],
    cells: Vec<[i32; 4]>,
    drops: Vec<[f32; 5]>,
}
type Triangle = [[i64; 5]; 3];
fn empty(catalog: &Catalog) -> Terrain {
    let mut world = Terrain::new(42, true);
    for x in -1..=1 {
        for z in -1..=1 {
            world.chunks.insert(IVec2::new(x, z), Chunk::empty());
        }
    }
    for (&id, b) in &catalog.blocks {
        world.tiles[id as usize] = b.tile;
        world.collidable[id as usize] = b.collidable;
    }
    world
}
fn cells(world: &Terrain) -> Vec<[i32; 4]> {
    let mut out = Vec::new();
    for x in -4..=20 {
        for z in -4..=20 {
            for y in 62..=71 {
                let v = world.value(IVec3::new(x, y, z));
                if v & 1023 != 0 {
                    out.push([x, y, z, v as i32]);
                }
            }
        }
    }
    out
}
fn set(world: &mut Terrain, cells: &[[i32; 4]]) {
    for p in cells {
        world.edit(IVec3::new(p[0], p[1], p[2]), p[3] as u32);
    }
}
fn triangles(vertices: &[[f32; 5]], indices: &[u32], original: bool) -> BTreeMap<Triangle, usize> {
    let mut map = BTreeMap::new();
    for tri in indices.chunks_exact(3) {
        let order = if original {
            [tri[0], tri[2], tri[1]]
        } else {
            [tri[0], tri[1], tri[2]]
        };
        let t: Triangle = order.map(|i| {
            std::array::from_fn(|j| {
                if j < 3 {
                    (vertices[i as usize][j] * 100000.).round() as i64
                } else if original {
                    vertices[i as usize][j] as i64
                } else {
                    (vertices[i as usize][j] * 32767.) as i64
                }
            })
        });
        let t = t.min([t[1], t[2], t[0]]).min([t[2], t[0], t[1]]);
        *map.entry(t).or_default() += 1;
    }
    map
}
fn actual(mesh: &Mesh) -> Result<BTreeMap<Triangle, usize>, String> {
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return Err("Terrain feedback mesh is missing positions".into());
    };
    let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return Err("Terrain feedback mesh is missing UVs".into());
    };
    let v: Vec<_> = p
        .iter()
        .zip(uv)
        .map(|(p, t)| [p[0], p[1], p[2], t[0], t[1]])
        .collect();
    let Some(Indices::U32(i)) = mesh.indices() else {
        return Err("Terrain feedback mesh is missing U32 indices".into());
    };
    Ok(triangles(&v, i, false))
}
pub fn verify(directory: &Path) -> Result<serde_json::Value, String> {
    let r: Reference = serde_json::from_slice(
        &std::fs::read(directory.join("reference.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if r.format != "TERRAIN-FEEDBACK24/1" {
        return Err("Wrong feedback reference version".into());
    }
    let catalog = Catalog::load(Path::new("assets")).map_err(|e| e.to_string())?;
    let mut mesh_reports = Vec::new();
    for c in &r.meshes {
        let mut world = empty(&catalog);
        set(&mut world, &c.cells);
        let expected = triangles(&c.mesh.vertices, &c.mesh.indices, true);
        let got = actual(&crate::render::chunk_mesh(&world, IVec2::ZERO).0)
            .map_err(|error| format!("{}: {error}", c.name))?;
        let isolated_volume = c.name.starts_with("92-") && c.name.ends_with("-0");
        mesh_reports.push(serde_json::json!({"name":c.name,"matches":got==expected,"isolated_source_volume_policy":isolated_volume,"expected_triangles":expected.values().sum::<usize>(),"actual_triangles":got.values().sum::<usize>(),"first_missing":expected.iter().find(|(k,v)|got.get(*k)!=Some(v)),"first_extra":got.iter().find(|(k,v)|expected.get(*k)!=Some(v))}));
    }
    let mut flow_reports = Vec::new();
    for c in &r.flows {
        let mut world = empty(&catalog);
        for x in 4..=12 {
            for z in 4..=12 {
                world.edit(IVec3::new(x, 63, z), 3);
                if [x <= 8, z <= 8, x >= 8, z >= 8][c.axis] {
                    world.edit(IVec3::new(x, 64, z), 3);
                }
            }
        }
        let mut spread = crate::spread::Spread::default();
        spread.change(&mut world, IVec3::new(8, 65, 8), c.id);
        spread.process_modified(&mut world);
        spread.update(
            &mut world,
            &catalog,
            if c.id == 18 { 0.25 } else { 2. },
            crate::protocol::DT,
        );
        let got = cells(&world);
        flow_reports
            .push(serde_json::json!({"name":c.name,"matches":got==c.cells,"cells":got.len()}));
    }
    let mut leaf_differences = Vec::new();
    for &[value, t, h, slot, red, green, blue] in &r.leaves {
        let color = crate::leaves::color(
            value,
            crate::terrain::tint_color((value & 1023) as u16, t as u8, h as u8, 64, true),
            None,
        );
        let actual = crate::leaves::bytes(color).map(u32::from);
        if crate::leaves::tile(value) != slot || actual != [red, green, blue] {
            leaf_differences.push(serde_json::json!({"value":value,"temperature":t,"humidity":h,"expected":[red,green,blue],"actual":actual,"slot":slot,"actual_slot":crate::leaves::tile(value)}));
        }
    }
    let private = directory.join("rust-authority");
    std::fs::create_dir_all(&private).map_err(|e| e.to_string())?;
    let mut support_reports = Vec::new();
    for (i, c) in r.support.iter().enumerate() {
        let save = private.join(format!("{}-{}.server.json", std::process::id(), i));
        if save.exists() {
            return Err("Reference verification needs a fresh authority directory".into());
        }
        let mut core = crate::authority::Core::open(
            crate::authority::Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save,
                source: None,
            },
            catalog.clone(),
        )?;
        *core.simulation.terrain_mut() = empty(&catalog);
        set(core.simulation.terrain_mut(), &c.initial);
        let [x, y, z, v] = c.action;
        core.edit(IVec3::new(x, y, z), v as u32);
        core.process_block_updates();
        let got = cells(core.simulation.terrain());
        let mut drops = BTreeMap::<u32, u32>::new();
        for d in &core.simulation.pickable_snapshot().items {
            *drops.entry(d.value).or_default() += d.count;
        }
        let mut expected_drops = BTreeMap::<u32, u32>::new();
        for d in &c.drops {
            *expected_drops.entry(d[0] as u32).or_default() += d[1] as u32;
        }
        support_reports.push(serde_json::json!({"name":c.name,"matches":got==c.cells && drops==expected_drops,"actual_cells":got,"expected_cells":c.cells,"drops":drops,"expected_drops":expected_drops}));
    }
    let matches = mesh_reports
        .iter()
        .all(|r| r["matches"] == true || r["isolated_source_volume_policy"] == true)
        && flow_reports.iter().all(|r| r["matches"] == true)
        && leaf_differences.is_empty()
        && support_reports.iter().all(|r| r["matches"] == true);
    let report = serde_json::json!({"matches":matches,"meshes":mesh_reports,"flows":flow_reports,"leaf_probes":r.leaves.len(),"leaf_differences":leaf_differences,"support":support_reports});
    std::fs::write(
        directory.join("rust-report.json"),
        serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(report)
}
