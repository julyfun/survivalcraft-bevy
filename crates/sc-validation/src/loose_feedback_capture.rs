//! Fresh private fixture before Runtime, then normal inputs and read-only observations.
use sc_client::{
    Session,
    client::Client,
};
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    mesh::VertexAttributeValues,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare(core: &mut sc_sim::authority::Core) -> Result<(), String> {
    crate::repair_capture::prepare(core, true)?;
    core.simulation
        .configure_player(core.local_owner.ok_or("Missing course owner")?, |a| {
            a.view.inventory.add_slot(1, 115, 1);
            a.view.pitch = -0.18;
        })?;
    core.edit(IVec3::new(0, 41, -3), 3);
    for (y, v) in [(42, 7), (43, 6), (44, 7)] {
        core.edit(IVec3::new(0, y, -3), v);
    }
    for (value, x, z) in [
        (3, -1.25, -2.5),
        (9, 1.5, -2.5),
        (132, -2.25, -4.5),
        (248, 2.5, -4.5),
    ] {
        core.simulation.add_pickable(
            value,
            1,
            [x, 40.1, z],
            Some([0.; 3]),
            None,
            core.simulation.time().calendar.game_time,
        );
    }
    core.save()
}
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    phase: u8,
    frames: u32,
    pending: bool,
    placed: Option<u64>,
    save: Option<u64>,
    records: Vec<serde_json::Value>,
    motion: Vec<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w, 's> {
    time: Res<'w, Time<Real>>,
    game: Res<'w, Session>,
    world: Res<'w, sc_world::terrain::Terrain>,
    ready: Res<'w, sc_render::world_ready::Bridge>,
    camera: Single<'w, 's, &'static Transform, With<sc_client::Player>>,
    moving: Query<
        'w,
        's,
        (
            &'static sc_render::moving_view::Moving,
            &'static Transform,
            &'static Mesh3d,
        ),
    >,
}
pub fn drive(
    mut state: ResMut<Capture>,
    v: View,
    mut client: ResMut<Client>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !state.enabled {
        return;
    }
    assert!(
        v.time.elapsed_secs() < 100.,
        "Loose feedback timeout phase{} notice{}",
        state.phase,
        v.game.notice
    );
    client.input = Input {
        active: v.game.playing,
        selected: 0,
        pitch: -0.18,
        ..default()
    };
    if !client.connected || state.pending || v.time.elapsed_secs() < 5. {
        return;
    }
    state.frames += 1;
    let mut shot = None;
    match state.phase {
        0 if v.ready.status().ready && state.frames > 90 => shot = Some("dark"),
        1 => {
            let p = IVec3::new(0, 41, -3);
            if v.world.get(p) != 0 {
                let d = p.as_vec3() + Vec3::splat(0.5) - v.camera.translation;
                client.input.selected = 1;
                client.input.yaw = (-d.x).atan2(-d.z);
                client.input.pitch = d.y.atan2(d.xz().length());
                client.input.dig = true;
                client.input.target = Some(Target {
                    cell: p.to_array(),
                    value: v.world.value(p),
                    revision: client.revision(sc_world::terrain::key(p)),
                });
            }
            if !v.moving.is_empty() && !client.moving.is_empty() {
                shot = Some("falling");
            }
        }
        2 if client.moving.is_empty()
            && !client.settled.is_empty()
            && v.moving.is_empty()
            && v.ready.status().ready =>
        {
            shot = Some("landed")
        }
        3 => {
            let p = IVec3::new(-2, 39, -3);
            let d = p.as_vec3() + Vec3::new(0.5, 1., 0.5) - v.camera.translation;
            client.input.yaw = (-d.x).atan2(-d.z);
            client.input.pitch = d.y.atan2(d.xz().length());
            // Normal player input reports its observed target on every frame,
            // including idle frames coalesced with the one-shot use edge.
            client.input.target = Some(Target {
                cell: p.to_array(),
                value: v.world.value(p),
                revision: client.revision(sc_world::terrain::key(p)),
            });
            let sequence = *state.placed.get_or_insert(client.sequence);
            if client.sequence == sequence {
                client.input.use_item = true;
            }
            if v.world.get(p + IVec3::Y) == 31 {
                state.phase = 4;
                state.frames = 0;
            }
        }
        4 if state.frames > 90 && v.world.light_at(IVec3::new(0, 41, -2)) >= 10 => {
            shot = Some("torch")
        }
        5 => {
            if let Some(before) = state.save {
                if client.saves_received > before {
                    if !sc_client::capture_output::json(
                        &mut exit,
                        "validation/loose-feedback.json",
                        &serde_json::json!({"records":state.records,"motion":state.motion,"saved":true,"ordinary_inputs":true,"post_runtime_state_injection":false}),
                    ) {
                        return;
                    }
                    state.enabled = false;
                    exit.write(AppExit::Success);
                }
            } else {
                state.save = Some(client.saves_received);
                client.queue(Intent::Save);
            }
        }
        _ => {}
    }
    if let Some(name) = shot {
        let path = format!("validation/loose-feedback-{name}.png");
        state
            .records
            .push(serde_json::json!({"stage":name,"image":path,"tick":client.tick}));
        state.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot(path)))
            .observe(captured);
    }
}
fn mesh_colors(mesh: Option<&Mesh>) -> Vec<[u8; 4]> {
    mesh.and_then(|m| m.attribute(Mesh::ATTRIBUTE_COLOR))
        .and_then(|a| {
            if let VertexAttributeValues::Float32x4(colors) = a {
                Some(
                    colors
                        .iter()
                        .map(|c| {
                            Color::linear_rgba(c[0], c[1], c[2], c[3])
                                .to_srgba()
                                .to_u8_array()
                        })
                        .collect(),
                )
            } else {
                None
            }
        })
        .unwrap_or_default()
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Observations<'w, 's> {
    scale: Res<'w, UiScale>,
    window: Single<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    meshes: Res<'w, Assets<Mesh>>,
    client: Res<'w, Client>,
    world: Res<'w, sc_world::terrain::Terrain>,
    moving: Query<
        'w,
        's,
        (
            &'static sc_render::moving_view::Moving,
            &'static Transform,
            &'static Mesh3d,
        ),
    >,
    drops: Query<
        'w,
        's,
        (
            &'static sc_render::dropped::Dropped,
            &'static Transform,
            &'static Mesh3d,
        ),
    >,
    row: Single<
        'w,
        's,
        (&'static ComputedNode, &'static UiGlobalTransform),
        With<sc_ui_hud::survival_hud::VitalRow>,
    >,
    temperature: Single<
        'w,
        's,
        (&'static ComputedNode, &'static UiGlobalTransform),
        With<sc_ui_hud::vitals_ui::TemperatureBar>,
    >,
    level: Single<
        'w,
        's,
        (&'static ComputedNode, &'static UiGlobalTransform),
        With<sc_ui_hud::survival_hud::LevelLabel>,
    >,
    item: Query<'w, 's, &'static Text, With<sc_ui_hud::ui::ItemName>>,
    perf: Performance<'w, 's>,
}
type Performance<'w, 's> = Single<
    'w,
    's,
    (
        &'static sc_ui_hud::performance_ui::Display,
        Option<&'static BackgroundColor>,
        Option<&'static TextShadow>,
    ),
>;
pub fn observe(mut state: ResMut<Capture>, o: Observations, mut exit: MessageWriter<AppExit>) {
    if !state.enabled {
        return;
    }
    let moving:Vec<_>=o.moving.iter().map(|(id,t,m)|serde_json::json!({"id":id.0,"position":t.translation.to_array(),"colors":mesh_colors(o.meshes.get(&m.0))})).collect();
    if (1..=2).contains(&state.phase) && state.motion.len() < 900 {
        state.motion.push(serde_json::json!({"tick":o.client.tick,"moving":moving,"authority":o.client.moving,"settled":o.client.settled,"static_bottom":o.world.get(IVec3::new(0,40,-3)),"dirty":o.world.mesh_pending(IVec2::new(0,-1))}));
    }
    if state.pending {
        let drops:Vec<_>=o.drops.iter().map(|(d,t,m)|serde_json::json!({"id":d.id,"position":t.translation.to_array(),"colors":mesh_colors(o.meshes.get(&m.0))})).collect();
        let Some(entry) = sc_client::capture_output::require_option(
            &mut exit,
            "Missing pending loose-item capture record",
            state.records.last_mut(),
        ) else {
            return;
        };
        entry["drops"] = serde_json::json!(drops);
        entry["pickables"] = serde_json::json!(o.client.pickables);
        entry["moving"] = serde_json::json!(moving);
        entry["selected_text"] = serde_json::json!({"entities":o.item.iter().count()});
        entry["hud"] = serde_json::json!({"physical_scale":o.scale.0*o.window.scale_factor(),"row_center":o.row.1.translation.to_array(),"row_size":o.row.0.size().to_array(),"temperature_center":o.temperature.1.translation.to_array(),"temperature_size":o.temperature.0.size().to_array(),"level_center":o.level.1.translation.to_array(),"level_size":o.level.0.size().to_array(),"performance_font":0,"performance_text":o.perf.0.value,"performance_background_alpha":o.perf.1.map_or(0.,|b|b.0.alpha()),"performance_shadow":o.perf.2.is_some()});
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
    state.frames = 0;
}
