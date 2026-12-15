//! Fresh private course, followed by ordinary inputs and read-only GPU evidence.
use sc_client::{
    Page,
    Session,
    client::Client,
};
use sc_world::protocol::{Input, Intent, Target};
use bevy::{
    mesh::VertexAttributeValues,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
pub fn prepare(c: &mut sc_sim::authority::Core) -> Result<(), String> {
    crate::hotbar_capture::prepare(c)?;
    c.simulation
        .configure_player(c.local_owner.ok_or("Missing course owner")?, |a| {
            a.view
                .inventory
                .slots
                .fill(sc_world::inventory::Slot::default());
            a.view.inventory.add_slot(0, 31, 40);
            a.view.inventory.add_slot(1, 115, 1);
            a.view.selected = 0;
            a.view.yaw = 0.;
            a.view.pitch = -0.3;
            a.view.position[1] += 1.;
            a.body
                .as_mut()
                .ok_or("Course player body is missing")?
                .position[1] += 1.;
            Ok::<(), String>(())
        })??;
    c.edit(IVec3::new(0, 65, 0), 3);
    for (cx, cz, id) in [(3, -5, 18), (-3, -5, 92)] {
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                c.edit(IVec3::new(x, 64, z), 3);
                if x == cx && z == cz {
                    c.edit(IVec3::new(x, 65, z), id | (16 << 14));
                } else {
                    c.edit(IVec3::new(x, 65, z), 3);
                }
            }
        }
    }
    for x in -2..=2 {
        for y in 65..=67 {
            c.edit(IVec3::new(x, y, -6), 3);
        }
    }
    c.edit(IVec3::new(-2, 66, -5), 197 | (2 << 14));
    for (x, d) in [(1, 15), (2, 7)] {
        c.edit(IVec3::new(x, 64, -3), if d & 8 != 0 { 8 } else { 168 });
        c.edit(IVec3::new(x, 65, -3), 174 | (d << 14));
    }
    c.edit(IVec3::new(0, 65, -4), 3);
    c.edit(IVec3::new(0, 66, -4), 139 | (4 << 14));
    c.edit(IVec3::new(0, 65, -2), 3);
    let chest_cell = IVec3::new(-3, 65, 3);
    c.edit(chest_cell, 45);
    let mut chest = c.add_chest(chest_cell)?;
    for (slot, (value, count)) in [
        (115, 1),
        (114, 1),
        (113, 1),
        (218, 1),
        (38, 1),
        (90, 1),
        (91, 1),
        (31, 40),
    ]
    .into_iter()
    .enumerate()
    {
        if !chest.add(slot, value, count) {
            return Err("Surface capture chest slot capacity mismatch".into());
        }
    }
    c.save()
}
#[derive(Resource, Default)]
pub struct Capture {
    enabled: bool,
    phase: u8,
    pending: bool,
    loading: bool,
    frames: u32,
    until: f64,
    use_sequence: Option<u64>,
    save: Option<u64>,
    records: Vec<serde_json::Value>,
    drops: Vec<serde_json::Value>,
    loading_frames: Vec<serde_json::Value>,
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
struct Shot {
    path: String,
    advance: bool,
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w, 's> {
    time: Res<'w, Time<Real>>,
    game: Res<'w, Session>,
    world: Res<'w, sc_world::terrain::Terrain>,
    ready: Res<'w, sc_render::world_ready::Bridge>,
    icons: Res<'w, sc_render::item_models::Icons>,
    camera: Single<'w, 's, &'static Transform, With<sc_client::Player>>,
}
pub fn drive(
    mut state: ResMut<Capture>,
    v: View,
    mut client: ResMut<Client>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    mut keys: ResMut<crate::client_options_capture::ReplayKeys>,
) {
    if !state.enabled {
        return;
    }
    assert!(
        v.time.elapsed_secs() < 150.,
        "Surface feedback timeout phase{} notice{}",
        state.phase,
        v.game.notice
    );
    client.input = Input {
        active: v.game.playing || v.game.page == Page::Craft,
        pitch: -0.3,
        ..default()
    };
    if !client.connected || state.pending {
        return;
    }
    state.frames += 1;
    let mut shot = None;
    if !state.loading && v.game.page == Page::Loading {
        state.loading = true;
        shot = Some(("loading", false));
    } else {
        match state.phase {
            0 if v.game.playing => {
                let ready = v.ready.status();
                assert!(ready.ready && ready.light_chunks == ready.required_light_chunks);
                shot = Some(("entry", true));
                state.until = v.time.elapsed_secs_f64() + 3.;
            }
            1 if v.time.elapsed_secs_f64() > state.until => {
                shot = Some(("liquid-a", true));
                state.until = v.time.elapsed_secs_f64() + 1.3;
            }
            2 if v.time.elapsed_secs_f64() > state.until => shot = Some(("liquid-b", true)),
            3 => {
                let p = IVec3::new(0, 65, -2);
                if v.world.get(p) != 0 {
                    aim(&mut client, &v, p);
                    client.input.dig = true;
                    client.input.selected = 1;
                } else if state.drops.len() >= 8 {
                    shot = Some(("drop", true));
                }
            }
            4 => {
                if v.camera.translation.x > -4.0 {
                    client.input.axes = [-1., 0., 0.];
                } else {
                    state.phase = 5;
                    state.frames = 0;
                }
            }
            5 => {
                if v.game.page == Page::Craft && v.game.bench.chest {
                    let occupied: Vec<_> = v
                        .game
                        .chest
                        .slots
                        .iter()
                        .filter(|s| s.count > 0)
                        .collect();
                    if state.frames > 70
                        && !occupied.is_empty()
                        && occupied.iter().all(|s| v.icons.image(s.value).is_some())
                    {
                        shot = Some(("tools", true));
                    }
                } else {
                    aim(&mut client, &v, IVec3::new(-3, 65, 3));
                    client.input.selected = 2;
                    let before = *state.use_sequence.get_or_insert(client.sequence);
                    client.input.use_item = client.sequence == before;
                }
            }
            6 => {
                keys.0.push((KeyCode::Escape, true));
                state.phase = 7;
                state.frames = 0;
            }
            7 => {
                keys.0.push((KeyCode::Escape, false));
                if v.game.playing && state.frames > 20 {
                    shot = Some(("ivy-side", true));
                }
            }
            8 => {
                if let Some(before) = state.save {
                    if client.saves_received > before {
                        if !sc_client::capture_output::json(
                            &mut exit,
                            "validation/surface-feedback.json",
                            &serde_json::json!({"records":state.records,"drop_frames":state.drops,"loading_frames":state.loading_frames,"saved":true,"ordinary_inputs":true,"post_runtime_state_injection":false}),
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
    }
    if let Some((name, advance)) = shot {
        let path = format!("validation/surface-feedback-{name}.png");
        state.records.push(serde_json::json!({"stage":name,"image":path,"tick":client.tick,"render":v.ready.status()}));
        state.pending = true;
        commands
            .spawn((Screenshot::primary_window(), Shot { path, advance }))
            .observe(captured);
    }
}
fn aim(client: &mut Client, v: &View, p: IVec3) {
    let d = p.as_vec3() + Vec3::splat(0.5) - v.camera.translation;
    client.input.yaw = (-d.x).atan2(-d.z);
    client.input.pitch = d.y.atan2(d.xz().length());
    client.input.target = Some(Target {
        cell: p.to_array(),
        value: v.world.value(p),
        revision: client.revision(sc_world::terrain::key(p)),
    });
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Observations<'w, 's> {
    game: Res<'w, Session>,
    client: Res<'w, Client>,
    ready: Res<'w, sc_render::world_ready::Bridge>,
    animation: Res<'w, sc_render::animated_texture::Animation>,
    images: Res<'w, Assets<Image>>,
    meshes: Res<'w, Assets<Mesh>>,
    atlas: Res<'w, sc_render::world_texture::WorldAtlas>,
    icons: Res<'w, sc_render::item_models::Icons>,
    drops: Query<
        'w,
        's,
        (
            &'static sc_render::dropped::Dropped,
            &'static Mesh3d,
            &'static Visibility,
        ),
    >,
    counts: Query<
        'w,
        's,
        (
            &'static sc_ui_hud::inventory_ui::CellText,
            &'static Text,
            &'static TextFont,
            Option<&'static TextShadow>,
            &'static Node,
        ),
    >,
    captions: Query<'w, 's, Entity, With<sc_ui_hud::ui::ItemName>>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<sc_client::Player>>,
    window: Single<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
}
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(14695981039346656037u64, |a, b| {
        (a ^ u64::from(*b)).wrapping_mul(1099511628211)
    })
}
fn tile_hash(image: &Image, slot: usize) -> Option<u64> {
    let side = image.texture_descriptor.size.width as usize;
    let tile = side / 16;
    let data = image.data.as_ref()?;
    let mut bytes = Vec::new();
    for y in slot / 16 * tile..(slot / 16 + 1) * tile {
        let i = (y * side + slot % 16 * tile) * 4;
        bytes.extend_from_slice(data.get(i..i + tile * 4)?);
    }
    Some(digest(&bytes))
}
pub fn observe(mut state: ResMut<Capture>, o: Observations, mut exit: MessageWriter<AppExit>) {
    if !state.enabled {
        return;
    }
    if state.loading_frames.len() < 1500 && (state.phase == 0 || state.loading_frames.len() < 5) {
        state.loading_frames.push(serde_json::json!({"playing":o.game.playing,"page":format!("{:?}",o.game.page),"render":o.ready.status()}));
    }
    if state.phase == 3 && state.drops.len() < 30 {
        for (drop, mesh, visible) in &o.drops {
            if let Some(item) = o
                .client
                .pickables
                .iter()
                .find(|p| p.id == drop.id && p.value & 1023 == 5)
                && let Some(mesh) = o.meshes.get(&mesh.0)
                && let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            {
                let max = colors
                    .iter()
                    .flat_map(|c| {
                        let s = Color::linear_rgba(c[0], c[1], c[2], c[3])
                            .to_srgba()
                            .to_u8_array();
                        s[..3].to_vec()
                    })
                    .max()
                    .unwrap_or(0);
                state.drops.push(serde_json::json!({"tick":o.client.tick,"id":item.id,"max_rgb":max,"visible":*visible!=Visibility::Hidden}));
            }
        }
    }
    if state.pending {
        let Some(entry) = sc_client::capture_output::require_option(
            &mut exit,
            "Missing pending surface capture record",
            state.records.last_mut(),
        ) else {
            return;
        };
        entry["captions"] = serde_json::json!(o.captions.iter().count());
        entry["camera"] = serde_json::json!(o.camera.1.translation().to_array());
        if let (Some(source), Some(world)) =
            (o.images.get(&o.atlas.source), o.images.get(&o.atlas.image))
        {
            let Some(((source, water), magma)) = sc_client::capture_output::require_option(
                &mut exit,
                "Surface atlas is missing CPU pixels for the source, water or magma",
                source
                    .data
                    .as_deref()
                    .zip(tile_hash(world, 189))
                    .zip(tile_hash(world, 141)),
            ) else {
                return;
            };
            entry["atlas"] = serde_json::json!({"source_hash":digest(source),"water":water,"magma":magma,"updates":o.animation.updates,"mips":world.texture_descriptor.mip_level_count});
        }
        let mut points = serde_json::Map::new();
        for (name, p) in [
            ("ivy", [-1.5, 66.5, -5.]),
            ("wild-rye", [1.5, 65.5, -2.5]),
            ("lamp", [0.5, 66.1, -3.5]),
            ("water", [3.5, 65.9, -4.5]),
            ("magma", [-2.5, 65.9, -4.5]),
        ] {
            if let Ok(p) = o
                .camera
                .0
                .world_to_viewport(o.camera.1, Vec3::from_array(p))
            {
                points.insert(
                    name.into(),
                    serde_json::json!((p * o.window.scale_factor()).to_array()),
                );
            }
        }
        entry["points"] = serde_json::Value::Object(points);
        entry["counts"]=serde_json::json!(o.counts.iter().filter(|(_,t,_,_,_)|!t.0.is_empty()).map(|(c,t,font,shadow,n)|serde_json::json!({"slot":c.0,"value":t.0,"pericles":sc_i18n::native_fonts::asset(&font.font,sc_i18n::native_fonts::PERICLES).is_some(),"shadow":shadow.is_some(),"right":format!("{:?}",n.right),"bottom":format!("{:?}",n.bottom)})).collect::<Vec<_>>());
        entry["chest"] = serde_json::json!(o.game.chest.slots);
        entry["tool_icons"] = serde_json::json!(o.game.chest.slots.iter()
            .filter(|s| s.count > 0)
            .filter_map(|s| {
                let size = o.icons.image(s.value)?.rect.size().as_uvec2();
                Some(serde_json::json!({"value": s.value, "width": size.x, "height": size.y}))
            }).collect::<Vec<_>>());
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
    if !sc_client::capture_output::screenshot(&mut exit, &shot.path, &event.image) {
        return;
    }
    state.pending = false;
    if shot.advance {
        state.phase += 1;
        state.frames = 0;
    }
}
