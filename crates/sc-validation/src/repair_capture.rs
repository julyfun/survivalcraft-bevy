//! Private native feedback course. All initialization precedes Runtime; thereafter
//! only ordinary keyboard/picking/Input/Save, with read-only render observations.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::{CursorMoved, PrimaryWindow, WindowEvent},
};
pub fn prepare(core: &mut sc_sim::authority::Core, cave: bool) -> Result<(), String> {
    crate::hotbar_capture::prepare(core)?;
    core.simulation
        .set_debug(Some(sc_world::debug_tools::Authority::new(
            sc_world::starter_supplies::Manifest::load(std::path::Path::new(
                "assets/config/debug-starter-chests.json",
            ))?,
        )));
    let owner = core
        .local_owner
        .ok_or("Cannot get owner for repair capture")?;
    core.simulation.configure_player(owner, |a| {
        a.view
            .inventory
            .slots
            .fill(sc_world::inventory::Slot::default());
        a.view.inventory.add_slot(0, 31, 40);
        a.view.selected = 0;
        a.view.yaw = 0.;
        a.view.pitch = -0.18;
        if cave {
            a.view.position = [0.5, 40. + sc_world::locomotion::EYE, 0.5];
            a.body = Some(sc_world::locomotion::Body {
                position: [0.5, 40., 0.5],
                ..default()
            });
        }
    })?;
    if cave {
        // Flat worlds are soil: carving directly below it correctly collapses
        // the ceiling. Build a stone shell before excavating the test chamber.
        for x in -4..=4 {
            for z in -8..=2 {
                for y in 39..=45 {
                    if x == -4 || x == 4 || z == -8 || z == 2 || y == 39 || y == 45 {
                        core.edit(IVec3::new(x, y, z), 3);
                    }
                }
            }
        }
        for x in -3..=3 {
            for z in -7..=1 {
                for y in 40..=44 {
                    core.edit(IVec3::new(x, y, z), 0);
                }
            }
        }
    } else {
        for (p, value) in [
            ([-2, 65, -3], 31 | (4 << 14)),
            ([0, 65, -3], 15),
            ([2, 65, -3], 92),
        ] {
            core.edit(IVec3::from_array(p), value);
        }
        for x in -3..=2 {
            core.edit(IVec3::new(x, 65, -5), 133 | (16 << 14));
        }
        core.edit(IVec3::new(3, 65, -5), 141 | (8 << 14));
        core.edit(IVec3::new(-4, 65, -5), 137 | (16 << 14));
        core.edit(IVec3::new(-2, 65, -6), 140 | (18 << 14));
    }
    core.save()
}
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    cave: bool,
    phase: u8,
    frames: u16,
    sub: u8,
    pending: bool,
    save: Option<u64>,
    records: Vec<serde_json::Value>,
    dig_frames: Vec<serde_json::Value>,
}
impl Capture {
    pub fn new(enabled: bool, cave: bool) -> Self {
        Self {
            enabled,
            cave,
            ..default()
        }
    }
}
#[derive(Component)]
struct Shot(String);
type Buttons<'w, 's> = Query<
    'w,
    's,
    (
        &'static sc_ui_hud::debug_ui::Control,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
>;
#[expect(
    clippy::too_many_arguments,
    reason = "private native input replay and read-only views"
)]
pub fn drive(
    mut capture: ResMut<Capture>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    time: Res<Time<Real>>,
    ready: Res<sc_render::world_ready::Bridge>,
    world: Res<sc_world::terrain::Terrain>,
    mut keys: ResMut<crate::client_options_capture::ReplayKeys>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    camera: Single<&Transform, With<sc_client::Player>>,
    buttons: Buttons,
    mut events: MessageWriter<WindowEvent>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !capture.enabled || capture.pending {
        return;
    }
    assert!(
        time.elapsed_secs() < 120.,
        "Repair capture timeout phase{} page{:?}",
        capture.phase,
        game.page
    );
    if !client.connected || !ready.status().ready || time.elapsed_secs() < 5. {
        if time.elapsed_secs() > 20. && capture.frames == 0 {
            eprintln!(
                "Repair native waiting: page={:?} playing={} connected={} render={}",
                game.page,
                game.playing,
                client.connected,
                serde_json::to_string(&ready.status()).unwrap_or_else(|error| error.to_string())
            );
            capture.frames = 1;
        }
        return;
    }
    capture.frames += 1;
    client.input = Input {
        active: game.playing,
        selected: game.selected as u8,
        ..default()
    };
    if capture.frames < 12 {
        return;
    }
    let mut shot = None;
    if capture.cave {
        match capture.phase {
            0 => {
                assert_eq!(world.light_at(IVec3::new(0, 41, -3)), 0);
                shot = Some("cave-dark");
            }
            1 => {
                let target = IVec3::new(0, 39, -3);
                let eye = camera.translation;
                let d = target.as_vec3() + Vec3::new(0.5, 1., 0.5) - eye;
                client.input.yaw = (-d.x).atan2(-d.z);
                client.input.pitch = d.y.atan2(d.xz().length());
                client.input.use_item = true;
                client.input.target = Some(Target {
                    cell: target.to_array(),
                    value: world.value(target),
                    revision: client.revision(sc_world::terrain::key(target)),
                });
                if capture.frames.is_multiple_of(120) {
                    eprintln!(
                        "Cave torch attempt: target={:?} value={} destination={} pitch={} notice={}",
                        target,
                        world.value(target),
                        world.value(target + IVec3::Y),
                        client.input.pitch,
                        game.notice
                    );
                }
                if world.get(target + IVec3::Y) == 31 {
                    capture.phase = 2;
                    capture.frames = 0;
                }
            }
            2 => {
                if world.light_at(IVec3::new(0, 41, -3)) >= 12 && capture.frames > 60 {
                    shot = Some("cave-torch");
                }
            }
            3 => {
                if capture.frames > 45 {
                    shot = Some("cave-torch-animated");
                }
            }
            4 => {
                let target = IVec3::new(1, 39, -3);
                let d = target.as_vec3() + Vec3::new(0.5, 1., 0.5) - camera.translation;
                client.input.yaw = (-d.x).atan2(-d.z);
                client.input.pitch = d.y.atan2(d.xz().length());
                client.input.dig = true;
                client.input.target = Some(Target {
                    cell: target.to_array(),
                    value: world.value(target),
                    revision: client.revision(sc_world::terrain::key(target)),
                });
            }
            _ => {
                finish(&mut capture, &mut client, &mut exit);
            }
        }
    } else {
        match capture.phase {
            0 => {
                assert!(game.playing && client.debug_access);
                shot = Some("gallery");
            }
            1 => {
                keys.0.push((KeyCode::F3, true));
                capture.phase = 2;
                capture.frames = 0;
            }
            2 => {
                if game.page == Page::Debug {
                    keys.0.push((KeyCode::F3, false));
                    shot = Some("debug-empty");
                }
            }
            3 => {
                let Some((_, _, transform, _)) = buttons.iter().find(|(b, n, _, v)| {
                    matches!(
                        b,
                        sc_ui_hud::debug_ui::Control::Run(sc_world::debug_tools::Action::Supplies)
                    ) && v.get()
                        && n.size().min_element() > 1.
                }) else {
                    return;
                };
                match capture.sub {
                    0 => {
                        events.write(WindowEvent::CursorMoved(CursorMoved {
                            window: window.0,
                            position: transform.translation / window.1.scale_factor(),
                            delta: None,
                        }));
                    }
                    1 | 2 => {
                        events.write(WindowEvent::MouseButtonInput(MouseButtonInput {
                            window: window.0,
                            button: MouseButton::Left,
                            state: if capture.sub == 1 {
                                ButtonState::Pressed
                            } else {
                                ButtonState::Released
                            },
                        }));
                    }
                    _ => {
                        capture.phase = 4;
                        capture.frames = 0;
                    }
                }
                capture.sub += 1;
            }
            4 => {
                if world
                    .chunks
                    .values()
                    .map(|c| c.positions_of(45).len())
                    .sum::<usize>()
                    >= 5
                {
                    keys.0.push((KeyCode::Equal, true));
                    capture.phase = 5;
                    capture.frames = 0;
                }
            }
            5 => {
                if game.personal_crafting.level == 2. {
                    keys.0.push((KeyCode::Equal, false));
                    shot = Some("debug-supplies-level2");
                }
            }
            6 => {
                keys.0.push((KeyCode::F3, true));
                capture.phase = 7;
                capture.frames = 0;
            }
            7 => {
                if game.playing {
                    keys.0.push((KeyCode::F3, false));
                    finish(&mut capture, &mut client, &mut exit);
                }
            }
            _ => unreachable!(),
        }
    }
    if let Some(name) = shot {
        let path = format!("validation/repairs-{name}.png");
        capture.records.push(serde_json::json!({"stage":name,"image":path,"tick":client.tick,"page":format!("{:?}",game.page),"level":game.personal_crafting.level,"camera":camera.translation.to_array(),"cave_light":world.light_at(IVec3::new(0,41,-3))}));
        capture.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot(path)))
            .observe(captured);
    }
}
fn finish(capture: &mut Capture, client: &mut Client, exit: &mut MessageWriter<AppExit>) {
    if let Some(saved) = capture.save {
        if client.saves_received <= saved {
            return;
        }
    } else {
        capture.save = Some(client.saves_received);
        client.queue(Intent::Save);
        return;
    }
    let name = if capture.cave { "cave" } else { "surface" };
    if !sc_client::capture_output::json(
        exit,
        format!("validation/repairs-{name}.json"),
        &serde_json::json!({"records":capture.records,"dig_frames":capture.dig_frames,"saved":true,"ordinary_input_and_picking":true,"post_runtime_core_session_camera_injection":false,"physical_input_claimed":false}),
    ) {
        return;
    }
    capture.enabled = false;
    exit.write(AppExit::Success);
}
/// Observe the first excavated revision even while readiness waits for relighting.
/// All values are read-only; inputs still pass through the normal authority above.
pub fn observe(
    mut capture: ResMut<Capture>,
    world: Res<sc_world::terrain::Terrain>,
    client: Res<Client>,
    flames: Res<sc_render::campfire_view::Presentation>,
    camera: Single<(&Transform, &sc_client::Player)>,
    mut commands: Commands,
    vitals: Query<(&ComputedNode, &UiGlobalTransform), With<sc_ui_hud::survival_hud::VitalRoot>>,
) {
    if !capture.enabled {
        return;
    }
    let frame = serde_json::json!({"tick":client.tick,"rtt_ms":client.rtt.milliseconds(client.rtt.now()),"bob":camera.1.bob.offset,
        "particles":flames.systems.items.iter().filter(|e|e.drawable).flat_map(|e|e.pool.particles.iter()).filter(|p|p.active).map(|p|serde_json::json!({"position":p.position,"slot":p.slot})).collect::<Vec<_>>()});
    if capture.pending
        && let Some(record) = capture.records.last_mut()
    {
        record["presentation"] = frame.clone();
        let mut bounds: Vec<_> = vitals.iter().map(|(n,t)| (t.translation.x,serde_json::json!({"center":t.translation.to_array(),"size":n.size().to_array()}))).collect();
        bounds.sort_by(|a, b| a.0.total_cmp(&b.0));
        record["vital_bounds"] =
            serde_json::json!(bounds.into_iter().map(|(_, v)| v).collect::<Vec<_>>());
    }
    if capture.cave
        && capture.phase == 4
        && !capture.pending
        && world.value(IVec3::new(1, 39, -3)) == 0
    {
        let p = IVec3::new(1, 39, -3);
        capture.dig_frames.push(serde_json::json!({"authority":world.light_at(p),"display":world.display_light_at(p),"below_top":sc_render::vertex_light::level(&world,p,4),"tick":client.tick}));
        let path = "validation/repairs-cave-excavated.png";
        capture.records.push(serde_json::json!({"stage":"cave-excavated","image":path,"tick":client.tick,"presentation":frame}));
        capture.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot(path.into())))
            .observe(captured);
    }
}
fn captured(
    event: On<ScreenshotCaptured>,
    shots: Query<&Shot>,
    mut capture: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(shot) = shots.get(event.entity) else {
        return;
    };
    if !sc_client::capture_output::screenshot(&mut exit, &shot.0, &event.image) {
        return;
    }
    capture.pending = false;
    capture.phase += 1;
    capture.frames = 0;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_authority_input_places_a_torch_in_the_sealed_cave() {
        let directory = tempfile::tempdir().unwrap();
        let mut core = sc_sim::authority::Core::open(
            sc_sim::authority::Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: directory.path().join("world.server.json"),
                source: None,
            },
            sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
        )
        .unwrap();
        prepare(&mut core, true).unwrap();
        let owner = core.local_owner.unwrap();
        let token = core.player(owner).unwrap().token.clone();
        core.join("Operator".into(), Some(&token)).unwrap();
        let target = IVec3::new(0, 39, -3);
        for _ in 0..12 {
            let actor = &core.player(owner).unwrap();
            let delta =
                target.as_vec3() + Vec3::new(0.5, 1., 0.5) - Vec3::from_array(actor.view.position);
            let input = Input {
                active: true,
                use_item: true,
                selected: 0,
                yaw: (-delta.x).atan2(-delta.z),
                pitch: delta.y.atan2(delta.xz().length()),
                target: Some(Target {
                    cell: target.to_array(),
                    value: core.simulation.terrain().value(target),
                    revision: core
                        .simulation
                        .chunk_revisions()
                        .get(&sc_world::terrain::key(target))
                        .copied()
                        .unwrap_or(0),
                }),
                ..default()
            };
            core.command(
                owner,
                actor.view.acknowledged + 1,
                core.tick(),
                Intent::Input(input),
            )
            .unwrap();
            core.step();
            if core.simulation.terrain().get(target + IVec3::Y) == 31 {
                return;
            }
        }
        panic!(
            "Torch placement failed: position={:?} count={} target={} destination={}",
            core.player(owner).unwrap().view.position,
            core.player(owner).unwrap().view.inventory.slot(0).count,
            core.simulation.terrain().value(target),
            core.simulation.terrain().value(target + IVec3::Y)
        );
    }
}
