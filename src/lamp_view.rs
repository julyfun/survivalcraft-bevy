//! Bounded Bevy illumination from server-replicated bulb intensity. No circuit simulation.
use crate::{Player, Session, render::Landscape};
use bevy::prelude::*;
use std::collections::BTreeSet;
#[derive(Component)]
pub struct Light([i32; 3]);
pub fn update(
    mut commands: Commands,
    game: Res<Session>,
    landscape: Option<Res<Landscape>>,
    player: Single<&Transform, With<Player>>,
    mut existing: Query<(Entity, &Light, &mut PointLight, &mut Transform), Without<Player>>,
) {
    let mut wanted = Vec::new();
    if game.started
        && let Some(scene) = landscape
    {
        for (point, level, face) in scene.lamp_sources.values().flatten() {
            let delta = point.as_vec3() + Vec3::splat(0.5) - player.translation;
            if delta.length_squared() <= 48. * 48. {
                wanted.push((delta.length_squared(), point.to_array(), *level, *face))
            }
        }
    }
    if wanted.len() > 24 {
        wanted.select_nth_unstable_by(24, |a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        wanted.truncate(24)
    }
    let mut present = BTreeSet::new();
    for (entity, cell, mut light, mut transform) in &mut existing {
        if let Some((_, _, level, face)) = wanted.iter().find(|(_, p, _, _)| *p == cell.0) {
            light.intensity = 1500. * f32::from(*level) / 15.;
            transform.translation = position(cell.0, *face);
            present.insert(cell.0);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (_, cell, level, face) in wanted {
        if !present.contains(&cell) {
            commands.spawn((
                Light(cell),
                PointLight {
                    color: Color::srgb(1., 0.95, 0.85),
                    intensity: 1500. * f32::from(level) / 15.,
                    range: 14.,
                    radius: 0.1,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(position(cell, face)),
            ));
        }
    }
}
fn position(cell: [i32; 3], face: u8) -> Vec3 {
    Vec3::from_array(cell.map(|v| v as f32)) + Vec3::splat(0.5)
        - 0.25
            * [
                Vec3::Z,
                Vec3::X,
                Vec3::NEG_Z,
                Vec3::NEG_X,
                Vec3::Y,
                Vec3::NEG_Y,
            ][face as usize]
}
