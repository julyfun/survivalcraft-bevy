//! Furnace UI layout coordinates and screen-space fire particle update.
use sc_client::{
    Page,
    Session,
};
use sc_core::noise::Random;
use sc_world::protocol::BenchTarget;
use bevy::prelude::*;
#[derive(Component)]
pub struct Only;
#[derive(Component)]
pub struct Bar(usize);
#[derive(Component)]
pub struct Flame(usize);
#[derive(Clone, Default)]
struct Particle {
    active: bool,
    position: Vec2,
    speed: f32,
    slot: usize,
    flip_x: bool,
    flip_y: bool,
    animation: f32,
    ttl: f32,
}
#[derive(Resource)]
pub struct Fire {
    particles: Vec<Particle>,
    random: Random,
    generate: f32,
    context: Option<BenchTarget>,
}
impl Default for Fire {
    fn default() -> Self {
        Self {
            particles: vec![Particle::default(); 100],
            random: Random::new(9217),
            generate: 0.,
            context: None,
        }
    }
}
impl Fire {
    fn step(&mut self, dt: f32, rate: f32) {
        self.generate += rate * dt;
        for p in &mut self.particles {
            if p.active {
                p.position.y += p.speed * dt;
                p.animation += dt;
                p.ttl -= dt;
                p.slot = (9. * p.animation / 1.25).max(0.) as usize;
                if p.ttl <= 0. || p.slot > 8 {
                    p.active = false;
                }
            } else if self.generate >= 1. {
                p.active = true;
                p.position = Vec2::new(68. * self.random.unit(), 40.);
                p.speed = -(0.75 + 0.5 * self.random.unit()) * 32.;
                self.random.unit(); // Original Float(0, AnimationOffset=0) still advances RNG.
                p.animation = 0.;
                p.ttl = 0.5 + 1.5 * self.random.unit();
                p.flip_x = self.random.range(0, 1) == 0;
                p.flip_y = self.random.range(0, 1) == 0;
                self.generate -= 1.;
            }
        }
        self.generate %= 1.;
    }
}
fn at(x: f32, y: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        ..default()
    }
}
pub fn contents(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Only,
        crate::ui::centered_text("Batch", 24., 72.),
        bevy::text::LetterSpacing::Px(5.),
        sc_i18n::i18n::Localized("ui-furnace-batch"),
        TextColor(Color::srgba(0., 0., 0., 64. / 255.)),
        Pickable::IGNORE,
        Node {
            width: Val::Px(144.),
            height: Val::Px(72.),
            ..at(28., 52.)
        },
    ));

    p.spawn((Only, at(64., 180.))).with_children(|p| {
        crate::inventory_ui::cell(p, sc_world::furnace::FUEL, 72.);
        p.spawn((
            crate::ui::centered_text("Fuel", 24., 72.),
            sc_i18n::i18n::Localized("ui-furnace-fuel"),
            TextColor(Color::srgba(0., 0., 0., 64. / 255.)),
            Pickable::IGNORE,
            Node {
                width: Val::Px(72.),
                height: Val::Px(72.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..at(0., 0.)
            },
        ));
    });
    for i in 0..8 {
        p.spawn((
            Only,
            Bar(i),
            ImageNode {
                rect: Some(Rect::new(567., 111., 583., 127.)),
                ..default()
            },
            Node {
                width: Val::Px(12.),
                height: Val::Px(12.),
                ..at(210., 120. + 12. * i as f32)
            },
            Pickable::IGNORE,
        ));
    }
    // Texture handles are bound in update after AssetServer becomes available.
    p.spawn((
        Only,
        Node {
            width: Val::Px(68.),
            height: Val::Px(40.),
            overflow: Overflow::clip(),
            ..at(64., 130.)
        },
        Pickable::IGNORE,
    ))
    .with_children(|p| {
        for i in 0..100 {
            p.spawn((
                Flame(i),
                ImageNode::default(),
                Pickable::IGNORE,
                Node {
                    width: Val::Px(32.),
                    height: Val::Px(32.),
                    ..at(0., 0.)
                },
            ));
        }
    });
    for i in 0..3 {
        p.spawn((
            Only,
            Node {
                width: Val::Px(24.),
                height: Val::Px(44.),
                border: UiRect::all(Val::Px(2.)),
                ..at(64. + 24. * i as f32, 130.)
            },
            BorderColor::all(Color::srgba(0., 0., 0., 0.4)),
            Pickable::IGNORE,
        ));
    }
}
type BarFilter = (Without<Flame>, With<Only>);
#[allow(clippy::too_many_arguments)]
pub fn update(
    game: Res<Session>,
    time: Res<Time>,
    assets: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut fire: Local<Fire>,
    mut only: Query<&mut Node, (With<Only>, Without<Flame>)>,
    mut bars: Query<(&Bar, &mut ImageNode), BarFilter>,
    mut flames: Query<(&Flame, &mut Node, &mut ImageNode), Without<Only>>,
) {
    let open = game.world_ui_page() == Page::Craft && game.bench.furnace;
    for mut node in &mut only {
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if open { Display::Flex } else { Display::None });
    }
    if !open {
        fire.context = None;
        return;
    }
    if fire.context != game.bench.target {
        *fire = Fire::default();
        fire.context = game.bench.target.clone();
    }
    fire.step(
        time.delta_secs().clamp(0., 0.1),
        if game.furnace.heat > 0. { 24. } else { 0. },
    );
    let texture: Handle<Image> = assets.load("imported/Textures/FireParticle.png");
    let tile = images
        .get(&texture)
        .map(|image| image.size().as_vec2() / 3.);
    for (id, mut node, mut image) in &mut flames {
        let p = &fire.particles[id.0];
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if p.active {
                Display::Flex
            } else {
                Display::None
            });
        node.left = Val::Px(p.position.x - 16.);
        node.top = Val::Px(p.position.y - 16.);
        image.image = texture.clone();
        image.flip_x = p.flip_x;
        image.flip_y = p.flip_y;
        if let Some(tile) = tile {
            let min = Vec2::new((p.slot % 3) as f32, (p.slot / 3) as f32) * tile;
            image.rect = Some(Rect::from_corners(min, min + tile));
        }
    }
    let atlas = assets.load("imported/Atlases/AtlasTexture.png");
    for (id, mut image) in &mut bars {
        image.image = atlas.clone();
        let blend = ((game.furnace.progress - id.0 as f32 / 8.) * 8.).clamp(0., 1.);
        let from = [48., 48., 48., 80.];
        let to = [96., 48., 0., 255.];
        let c: [u8; 4] = std::array::from_fn(|i| (from[i] + (to[i] - from[i]) * blend) as u8);
        image.color = Color::srgba_u8(c[0], c[1], c[2], c[3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    #[derive(Deserialize)]
    struct Data {
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        dt: f32,
        rate: f32,
        generate: f32,
        random: u64,
        particles: Vec<ExpectedParticle>,
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct ExpectedParticle {
        active: bool,
        position: [f32; 2],
        speed: f32,
        slot: usize,
        flip_x: bool,
        flip_y: bool,
        animation: f32,
        ttl: f32,
    }
    #[test]
    fn original_screen_space_fire_particles() {
        let data: Data = serde_json::from_reader(flate2::read::GzDecoder::new(
            &sc_core::test_fixtures::include_fixture_bytes!("furnace24/fire.json.gz")[..],
        ))
        .unwrap();
        let mut fire = Fire::default();
        for (i, f) in data.frames.into_iter().enumerate() {
            fire.step(f.dt, f.rate);
            assert_eq!(fire.random.state(), f.random, "frame {i} random");
            assert_eq!(fire.generate, f.generate, "frame {i} generation");
            for (p, e) in fire.particles.iter().zip(f.particles) {
                assert_eq!(
                    ExpectedParticle {
                        active: p.active,
                        position: p.position.to_array(),
                        speed: p.speed,
                        slot: p.slot,
                        flip_x: p.flip_x,
                        flip_y: p.flip_y,
                        animation: p.animation,
                        ttl: p.ttl
                    },
                    e,
                    "frame {i}"
                );
            }
        }
    }
    #[derive(Deserialize)]
    struct Placements {
        placements: Vec<Placement>,
    }
    #[derive(Deserialize)]
    struct Placement {
        item: u32,
        face: usize,
        forward: [f32; 3],
        value: u32,
    }
    #[test]
    fn original_furnace_placement_and_rendered_geometry() {
        let data: Placements = serde_json::from_slice(sc_core::test_fixtures::include_json!(
            "furnace24/presentation.json"
        ))
        .unwrap();
        for p in data.placements {
            assert_eq!(
                sc_world::shapes::placement(p.item, 3, p.face, 0.5, Vec3::from_array(p.forward)),
                (p.value, false)
            );
        }
        let actual: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/furnace-shapes24.json")).unwrap();
        let reference: serde_json::Value = serde_json::from_slice(
            sc_core::test_fixtures::include_json!("furnace24/presentation.json"),
        )
        .unwrap();
        assert_eq!(actual, reference);
        for id in [64, 65] {
            for data in 0..4 {
                let v = sc_world::shapes::variant(id | (data << 14)).unwrap();
                assert!(!v.vertices.is_empty() && !v.indices.is_empty());
                assert!(v.vertices.iter().all(|v| v[5] < 6.));
                assert_eq!(
                    sc_world::shapes::boxes(id | (data << 14)),
                    &sc_world::shapes::CUBE
                );
            }
        }
    }
}
