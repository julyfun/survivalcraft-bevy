//! Private construction before Runtime; after entry only ordinary client inputs.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::{Intent, Target};
use bevy::{
    mesh::VertexAttributeValues,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare(c: &mut sc_sim::authority::Core, id: u16) -> Result<(), String> {
    crate::hotbar_capture::prepare(c)?;
    for x in -9..=9 {
        for z in -10..=9 {
            for y in 64..=70 {
                c.edit(IVec3::new(x, y, z), 0);
            }
            c.edit(IVec3::new(x, 63, z), 3);
            if z >= -4 {
                c.edit(IVec3::new(x, 64, z), 3);
            }
        }
    }
    // A continuous sand surface and cutout plants at five to ten meters.
    for x in -4..=3 {
        for z in -10..=-7 {
            c.edit(IVec3::new(x, 64, z), 7);
        }
    }
    for (x, z, block) in [(-1, -6, 204 | (10 << 14)), (0, -8, 28), (1, -10, 99)] {
        c.edit(IVec3::new(x, 64, z), 2);
        c.edit(IVec3::new(x, 65, z), block);
    }
    // Construct support before dependents, exactly as normal placement requires.
    c.edit(IVec3::new(3, 64, -4), 7);
    for y in 65..=67 {
        c.edit(IVec3::new(3, y, -4), 127);
    }
    for x in 2..=4 {
        for y in 64..=68 {
            c.edit(IVec3::new(x, y, -5), 3);
        }
    }
    for y in 65..=66 {
        c.edit(IVec3::new(1, y, -4), 9);
    }
    c.edit(IVec3::new(1, 67, -4), 12);
    for (x, data) in [(-5, 0), (-4, 16), (-3, 24)] {
        c.edit(IVec3::new(x, 65, -4), 10);
        c.edit(IVec3::new(x, 66, -4), 13 | (data << 14));
    }
    for (x, data) in [(-2.5, 12), (-3.5, 15), (-4.5, 16)] {
        c.simulation.add_pickable(
            12 | (data << 14),
            1,
            [x, 65.3, -1.5],
            Some([0.; 3]),
            None,
            c.simulation.time().elapsed,
        );
    }
    c.simulation
        .configure_player(c.local_owner.ok_or("Missing course owner")?, |a| {
            a.view
                .inventory
                .slots
                .fill(sc_world::inventory::Slot::default());
            a.view
                .inventory
                .add_slot(0, if id == 18 { 91 } else { 93 }, 1);
            a.view.inventory.add_slot(1, 115, 1);
            a.view.selected = 0;
            a.view.position = [0.5, 66.65, 0.5];
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
                a.view.position,
            )));
        })?;
    c.save()
}
#[derive(Resource, Default)]
pub struct Capture {
    pub id: Option<u16>,
    phase: u8,
    pending: bool,
    until: f64,
    sent: Option<u64>,
    save: Option<u64>,
    records: Vec<serde_json::Value>,
}
impl Capture {
    pub fn new(id: Option<u16>) -> Self {
        Self { id, ..default() }
    }
}
#[derive(Component)]
struct Shot(String);
fn aim(client: &mut Client, camera: &Transform, world: &sc_world::terrain::Terrain, p: IVec3) {
    let d =
        p.as_vec3() + Vec3::new(0.5, if p.y == 64 { 1. } else { 0.5 }, 0.5) - camera.translation;
    client.input.yaw = (-d.x).atan2(-d.z);
    client.input.pitch = d.y.atan2(d.xz().length());
    client.input.target = Some(Target {
        cell: p.to_array(),
        value: world.value(p),
        revision: client.revision(sc_world::terrain::key(p)),
    });
}
#[expect(
    clippy::too_many_arguments,
    reason = "private native observation resources"
)]
pub fn drive(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    mut client: ResMut<Client>,
    game: Res<Session>,
    world: Res<sc_world::terrain::Terrain>,
    time: Res<Time>,
    camera: Single<&Transform, With<sc_client::Player>>,
    ready: Res<sc_render::world_ready::Bridge>,
    locale: Res<sc_i18n::i18n::I18n>,
    meshes: Res<Assets<Mesh>>,
    drops: Query<(&sc_render::dropped::Dropped, &Mesh3d)>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(id) = state.id else { return };
    assert!(
        time.elapsed_secs() < 65.,
        "Terrain edge capture timed out at phase {}: {}",
        state.phase,
        game.notice
    );
    if state.pending || !game.playing {
        return;
    }
    let source = IVec3::new(0, 65, -4);
    let support = source - IVec3::Y;
    let mut shot = None;
    match state.phase {
        0 => {
            aim(&mut client, &camera, &world, support);
            if ready.status().ready && time.elapsed_secs() > 3. {
                shot = Some("before");
            }
        }
        1 => {
            aim(&mut client, &camera, &world, support);
            client.input.selected = 0;
            if world.get(source) == id {
                state.phase = 2;
                state.until = time.elapsed_secs_f64() + 0.1;
            } else {
                if state.sent.is_none() {
                    state.sent = Some(client.sequence);
                    state.until = time.elapsed_secs_f64() + 1.;
                }
                client.input.use_item = state.sent == Some(client.sequence);
                if time.elapsed_secs_f64() > state.until
                    && game.inventory.slots[0].value & 1023 != 90
                {
                    state.sent = None;
                }
            }
        }
        2 => {
            aim(&mut client, &camera, &world, source);
            if world.get(source + IVec3::NEG_Z) == id {
                shot = Some("first-spread");
                state.until = time.elapsed_secs_f64() + 0.8;
            }
        }
        3 => {
            aim(&mut client, &camera, &world, IVec3::new(-4, 66, -4));
            if time.elapsed_secs_f64() > state.until {
                shot = Some("leaves");
                state.until = time.elapsed_secs_f64() + 0.5;
            }
        }
        4 => {
            aim(&mut client, &camera, &world, IVec3::new(3, 66, -4));
            if time.elapsed_secs_f64() > state.until {
                shot = Some("cactus");
                state.until = time.elapsed_secs_f64() + 0.3;
            }
        }
        5 => {
            aim(&mut client, &camera, &world, IVec3::new(3, 65, -4));
            client.input.selected = 1;
            client.input.dig = true;
            if world.get(IVec3::new(3, 65, -4)) != 127 && time.elapsed_secs_f64() > state.until {
                client.input.dig = false;
                shot = Some("support-broken");
            }
        }
        6 => {
            if let Some(before) = state.save {
                if client.saves_received > before {
                    let path = format!("validation/terrain-edge-{id}-{}.json", locale.code());
                    if !sc_client::capture_output::json(
                        &mut exit,
                        path,
                        &serde_json::json!({"fluid":id,"records":state.records,"ordinary_inputs":true,"post_runtime_injection":false,"saved":true}),
                    ) {
                        return;
                    }
                    state.id = None;
                    exit.write(AppExit::Success);
                }
            } else {
                state.save = Some(client.saves_received);
                client.queue(Intent::Save);
            }
        }
        _ => {}
    }
    if let Some(stage) = shot {
        let colors: Vec<_> = drops
            .iter()
            .filter_map(|(d, m)| {
                let item = client
                    .pickables
                    .iter()
                    .find(|p| p.id == d.id && sc_render::leaves::supported(p.value))?;
                let mesh = meshes.get(&m.0)?;
                let VertexAttributeValues::Float32x4(colors) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)?
                else {
                    return None;
                };
                assert!(
                    colors
                        .iter()
                        .flatten()
                        .all(|c| c.is_finite() && *c >= 0. && *c <= 1.)
                );
                Some(serde_json::json!({"value":item.value,"colors":colors}))
            })
            .collect();
        let mut fluids = Vec::new();
        for x in -4..=4 {
            for z in -8..=1 {
                for y in 63..=66 {
                    let p = IVec3::new(x, y, z);
                    if world.get(p) == id {
                        fluids.push((p.to_array(), world.value(p)));
                    }
                }
            }
        }
        let fire = world
            .chunks
            .values()
            .map(|c| c.positions_of(104).len())
            .sum::<usize>();
        let path = format!("validation/terrain-edge-{id}-{}-{stage}.png", locale.code());
        state.records.push(serde_json::json!({"stage":stage,"image":path,"tick":client.tick,"fluids":fluids,"fire_cells":fire,"leaf_drops":colors}));
        state.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot(path)))
            .observe(captured);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut state: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    if !sc_client::capture_output::screenshot(&mut exit, &shot.0, &event.image) {
        return;
    }
    state.pending = false;
    state.phase += 1;
}
