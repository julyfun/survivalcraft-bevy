use super::{ATTRIBUTE_PACKED_COLOR, ATTRIBUTE_PREVIOUS_COLOR};
use bevy::{mesh::VertexAttributeValues::Unorm8x4, platform::hash::fixed_hash_one, prelude::*};

pub(crate) const FADE_SECONDS: f32 = 0.4;

pub(super) fn remaining(start: f32, now: f32) -> f32 {
    (1. - (now - start) / FADE_SECONDS).clamp(0., 1.)
}

type Colors = Box<[[u8; 4]]>;

#[derive(Component)]
pub struct VertexLight {
    topology: u64,
    target: Colors,
    from: Colors,
    start: f32,
}

impl VertexLight {
    // Quantize once so a new transition starts at the shader's displayed color.
    pub(crate) fn weight(&mut self, now: f32) -> u8 {
        if self.from.is_empty() {
            return 0;
        }
        let weight = (remaining(self.start, now) * 255.).round() as u8;
        if weight == 0 {
            self.from = Box::default();
        }
        weight
    }

    fn displayed(&mut self, now: f32) -> Colors {
        let weight = u32::from(self.weight(now));
        let mut colors = std::mem::take(&mut self.target);
        for (dst, src) in colors.iter_mut().zip(&self.from) {
            for i in 0..3 {
                dst[i] = ((u32::from(dst[i]) * (255 - weight) + u32::from(src[i]) * weight + 127)
                    / 255) as u8;
            }
        }
        colors
    }

    pub(super) fn prepare(
        mesh: &mut Mesh,
        old: Option<&mut Self>,
        now: f32,
        sky_changed: bool,
    ) -> Option<Self> {
        let (Some(positions), Some(uv), Some(indices), Some(Unorm8x4(colors))) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_UV_0),
            mesh.get_index_buffer_bytes(),
            mesh.attribute(ATTRIBUTE_PACKED_COLOR),
        ) else {
            unreachable!()
        };
        let topology = fixed_hash_one((positions.get_bytes(), uv.get_bytes(), indices));
        let mut from = Colors::default();
        let mut start = now;
        if let Some(old) = old.filter(|v| v.topology == topology) {
            if *old.target == **colors {
                return None;
            }
            if sky_changed {
                from = old.displayed(now);
            } else if !old.from.is_empty() {
                // Snap edited vertices at both endpoints without restarting the sky fade.
                start = old.start;
                from = std::mem::take(&mut old.from);
                for ((src, prev), next) in from.iter_mut().zip(&old.target).zip(colors) {
                    if prev != next {
                        *src = *next;
                    }
                }
            }
        }
        let previous = if from.is_empty() {
            colors.clone()
        } else {
            from.to_vec()
        };
        let target = colors.clone().into_boxed_slice();
        mesh.insert_attribute(ATTRIBUTE_PREVIOUS_COLOR, Unorm8x4(previous));
        Some(Self {
            topology,
            target,
            from,
            start,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MeshBuilder;

    fn triangle(level: u8) -> Mesh {
        let mut b = MeshBuilder::new(true);
        b.pos = vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]];
        b.uv = vec![[0.; 2]; 3];
        b.packed_colors = vec![[level, level, level, 255]; 3];
        b.indices = vec![0, 1, 2];
        b.finish()
    }

    #[test]
    fn light_reverses_from_the_displayed_value_and_releases_history() {
        let mut first = VertexLight::prepare(&mut triangle(255), None, 0., false).unwrap();
        assert_eq!(first.weight(0.), 0);
        let mut dark = VertexLight::prepare(&mut triangle(0), Some(&mut first), 0., true).unwrap();
        assert_eq!(dark.weight(0.), 255);
        assert!(VertexLight::prepare(&mut triangle(0), Some(&mut dark), 0.1, false).is_none());
        let mut bright =
            VertexLight::prepare(&mut triangle(200), Some(&mut dark), 0.2, true).unwrap();
        assert_eq!(bright.from[0], [128, 128, 128, 255]);
        assert_eq!(bright.weight(0.6), 0);
        assert!(bright.from.is_empty());
    }

    #[test]
    fn local_edit_keeps_the_sky_fade_on_untouched_vertices() {
        let mut day = VertexLight::prepare(&mut triangle(255), None, 0., false).unwrap();
        let mut dusk = VertexLight::prepare(&mut triangle(0), Some(&mut day), 0., true).unwrap();
        let mut mesh = triangle(0);
        let Some(Unorm8x4(colors)) = mesh.attribute_mut(ATTRIBUTE_PACKED_COLOR) else {
            unreachable!()
        };
        colors[0] = [200, 200, 200, 255];
        let mut next = VertexLight::prepare(&mut mesh, Some(&mut dusk), 0.2, false).unwrap();
        assert_eq!(next.weight(0.2), 128);
        assert_eq!(next.from[0], next.target[0]);
        assert_eq!(next.from[1], [255; 4]);
        assert_eq!(next.weight(0.4), 0);
    }

    #[test]
    fn equal_vertex_count_does_not_imply_matching_geometry() {
        let mut old = VertexLight::prepare(&mut triangle(255), None, 0., false).unwrap();
        let mut mesh = triangle(0);
        mesh.insert_indices(bevy::mesh::Indices::U16(vec![2, 1, 0]));
        let mut next = VertexLight::prepare(&mut mesh, Some(&mut old), 0., true).unwrap();
        assert_eq!(next.weight(0.), 0);
    }
}
