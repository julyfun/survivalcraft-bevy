use crate::{Vertex, air_fog_view, sky};
use bevy::prelude::*;
use sc_world::{locomotion, terrain::Terrain};

pub(super) struct Contact {
    pub entity: Entity,
    mesh: Handle<Mesh>,
    vertices: Vec<Vertex>,
}

impl Contact {
    pub fn spawn(
        root: Entity,
        commands: &mut Commands,
        assets: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<air_fog_view::FogMaterial>,
    ) -> Self {
        let mesh = meshes.add(sky::mesh(&[], &[]));
        let material = materials.add(air_fog_view::material(StandardMaterial {
            base_color_texture: Some(assets.load("imported/Textures/Shadow.png")),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }));
        let entity = commands
            .spawn((
                ChildOf(root),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                bevy::light::NotShadowCaster,
            ))
            .id();
        Self {
            entity,
            mesh,
            vertices: Vec::new(),
        }
    }

    pub fn update(&mut self, terrain: &Terrain, root: &Transform, meshes: &mut Assets<Mesh>) {
        let vertices = project(terrain, root);
        if self.vertices == vertices {
            return;
        }
        let Some(mut mesh) = meshes.get_mut(&self.mesh) else {
            return;
        };
        let indices: Vec<_> = (0..vertices.len() as u32)
            .step_by(4)
            .flat_map(|i| [i, i + 1, i + 2, i + 2, i + 3, i])
            .collect();
        *mesh = sky::mesh(&vertices, &indices);
        self.vertices = vertices;
    }
}

// Clip one footprint to the top faces below the feet, preserving UVs across block edges.
fn project(terrain: &Terrain, root: &Transform) -> Vec<Vertex> {
    const RADIUS: f32 = 0.65;
    const REACH: f32 = 2.;
    let feet = root.translation;
    let local = root.compute_affine().inverse();
    let min = feet - Vec3::new(RADIUS, REACH, RADIUS);
    let max = feet + Vec3::new(RADIUS, 0.03, RADIUS);
    let mut faces = Vec::new();
    for (lo, hi) in locomotion::collision_bounds(terrain, min, max) {
        let a = min.xz().max(lo.xz());
        let b = max.xz().min(hi.xz());
        if hi.y > min.y && hi.y <= max.y && a.cmplt(b).all() {
            faces.push((a, b, hi.y));
        }
    }
    // Skip covered floors and moving blocks indexed by multiple chunks.
    faces.sort_unstable_by(|a, b| b.2.total_cmp(&a.2));
    let mut vertices = Vec::with_capacity(faces.len() * 4);
    for (i, &(a, b, height)) in faces.iter().enumerate() {
        if faces[..i]
            .iter()
            .any(|(lo, hi, _)| lo.cmple(a).all() && hi.cmpge(b).all())
        {
            continue;
        }
        let gap = (feet.y - height).max(0.);
        let alpha = (160. * (1. - gap / REACH)) as u8;
        for (x, z) in [(a.x, a.y), (a.x, b.y), (b.x, b.y), (b.x, a.y)] {
            vertices.push(Vertex {
                p: local
                    .transform_point3(Vec3::new(x, height + 0.003, z))
                    .to_array(),
                uv: ((Vec2::new(x, z) - min.xz()) / (2. * RADIUS)).to_array(),
                color: [0, 0, 0, alpha],
            });
        }
    }
    vertices
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clothing_view::{ClothingExtension, clothing_material};
    use bevy::pbr::MaterialExtension;

    #[test]
    fn only_world_clothing_uses_shadow_cutouts() {
        assert!(ClothingExtension::enable_shadows());
        let world = clothing_material(default(), Some(Color::WHITE));
        let preview = clothing_material(default(), None);
        assert_eq!(world.base.alpha_mode, AlphaMode::Mask(0.001));
        assert_eq!(preview.base.alpha_mode, AlphaMode::Premultiplied);
    }

    #[test]
    fn moving_platform_across_a_chunk_boundary_receives_one_shadow() {
        use sc_world::moving_blocks::{self, Block, Kind, Set};
        let mut terrain = Terrain::new(42, true);
        let position = [15.5, 90., 5.];
        terrain.moving = moving_blocks::colliders(&[Set {
            id: 1,
            kind: Kind::LooseColumn,
            position,
            start: position,
            target: [15.5, 89., 5.],
            velocity: [0., -1., 0.],
            speed: 1.,
            acceleration: 0.,
            drag: 0.,
            blocks: vec![Block {
                offset: [0; 3],
                value: 3,
            }],
        }]);
        assert_eq!(
            project(&terrain, &Transform::from_xyz(16., 91., 5.5)).len(),
            4
        );
    }

    #[test]
    fn footprint_clips_to_steps_and_fades_above_the_surface() {
        let mut terrain = Terrain::new(42, true);
        terrain
            .chunks
            .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
        let cell = IVec3::new(5, 90, 5);
        terrain.edit(cell, 48); // two stair treads
        let mut root = Transform::from_xyz(5.5, 91., 5.5)
            .with_rotation(Quat::from_rotation_y(1.2))
            .with_scale(Vec3::new(0.92, 0.96, 0.92));
        let steps = project(&terrain, &root);
        assert_eq!(steps.len(), 8);
        for face in steps.chunks_exact(4) {
            for v in face {
                let p = root.transform_point(Vec3::from_array(v.p));
                assert!((4.999..6.001).contains(&p.x) && (4.999..6.001).contains(&p.z));
                let top = if p.y > 90.75 { 91. } else { 90.5 };
                assert!((p.y - top - 0.003).abs() < 0.0001);
            }
        }
        terrain.edit(cell - IVec3::Y, 3);
        terrain.edit(cell, 52); // lower slab
        root.translation.y = 90.5;
        let grounded = project(&terrain, &root);
        assert_eq!(grounded.len(), 4);
        assert!((grounded[0].p[1] - 0.003 / root.scale.y).abs() < 0.0001);
        root.translation.y += 1.;
        assert!(project(&terrain, &root)[0].color[3] < grounded[0].color[3]);
        root.translation.y += 1.;
        assert!(project(&terrain, &root).is_empty());
    }
}
