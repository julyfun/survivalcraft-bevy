use bevy::{asset::RenderAssetUsages, image::ImageSampler, input::{mouse::MouseWheel, touch::Touches}, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use sc_client::{client::Client, Session};
use sc_render::world_texture::WorldAtlas;
use sc_world::{horizon, terrain::{self, Terrain}};
use std::ops::Range;
use crate::SurfaceCache;

const W: u32 = 512;
const H: u32 = 320;
const EMPTY_RGBA: [u8; 4] = [35, 35, 31, 255];

#[derive(Resource)]
struct MapView {
    center: Vec2,
    zoom: f32,
    image: Handle<Image>,
    overlay_dirty: bool,
    chunks_covered_all: bool,
    seed_bg: Vec<u8>,
    last_view: Option<(Vec2, f32, bool, bool)>,
    seed_view: Option<(Vec2, f32, bool, bool)>,
    visits_revision: u64,
    world: Option<[u8; 16]>,
    drag: Option<Vec2>,
    pinch: Option<f32>,
    avatar_skin: String,
    geography: Option<(u32, sc_core::noise::Continent, sc_core::noise::Geography)>,
}

#[derive(Component)]
struct Panel;
#[derive(Component)]
struct MapImage;
#[derive(Component)]
struct Avatar;
#[derive(Component)]
struct MapFrame;
#[derive(Component)]
struct RemoteAvatar { id: u64, skin: String }

pub fn install(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(Update, (update, update_ui, remote_avatars, input, draw).chain());
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new_fill(Extent3d { width: W, height: H, depth_or_array_layers: 1 }, TextureDimension::D2, &[30, 30, 30, 255], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::nearest();
    let handle = images.add(image);
    commands.insert_resource(MapView { center: Vec2::ZERO, zoom: 2., image: handle.clone(), overlay_dirty: true, chunks_covered_all: false, seed_bg: Vec::new(), last_view: None, seed_view: None, visits_revision: 0, world: None, drag: None, pinch: None, avatar_skin: String::new(), geography: None });
    let mut root = sc_ui_hud::ui::inventory_panel_root();
    root.padding.left = Val::Px(64.);
    root.padding.right = Val::Px(64.);
    commands.spawn((Panel, sc_ui_hud::ui::panel_motion::Motion::default(), Visibility::Hidden, sc_ui_hud::ui::INVENTORY_PANEL, Pickable::IGNORE, Node { min_width: Val::Px(0.), min_height: Val::Px(0.), ..root })).with_children(|p| {
        p.spawn((Node { width: Val::Px(806.), max_width: Val::Percent(100.), max_height: Val::Percent(100.), min_width: Val::Px(0.), min_height: Val::Px(0.), aspect_ratio: Some(806. / 518.), padding: UiRect::all(Val::Px(12.)), border: UiRect::all(Val::Px(3.)), border_radius: BorderRadius::all(Val::Px(6.)), ..default() }, BorderColor::all(Color::srgb_u8(72, 69, 54)), BackgroundColor(Color::srgb_u8(110, 106, 83)))).with_children(|p| {
        p.spawn((MapFrame, Node { width: Val::Percent(100.), height: Val::Percent(100.), min_width: Val::Px(0.), min_height: Val::Px(0.), border: UiRect::all(Val::Px(4.)), overflow: Overflow::clip(), ..default() }, BorderColor { top: Color::srgb_u8(65, 62, 50), left: Color::srgb_u8(65, 62, 50), right: Color::srgb_u8(157, 150, 119), bottom: Color::srgb_u8(157, 150, 119) }, BackgroundColor(Color::BLACK))).with_children(|p| {
            p.spawn((MapImage, ImageNode { image: handle, image_mode: NodeImageMode::Stretch, ..default() }, Node { position_type: PositionType::Absolute, width: Val::Percent(100.), height: Val::Percent(100.), min_width: Val::Px(0.), min_height: Val::Px(0.), ..default() }));
            p.spawn((Avatar, ImageNode::default(), Node { position_type: PositionType::Absolute, width: Val::Px(24.), height: Val::Px(24.), ..default() }));
        });
        });
    });
}

#[derive(bevy::ecs::system::SystemParam)]
struct MapNodes<'w, 's> {
    frame: Query<'w, 's, Entity, With<MapFrame>>,
    image: Query<'w, 's, &'static ComputedNode, With<MapImage>>,
}
fn position_avatar(node: &mut Node, position: Vec2, size: Vec2, view: &MapView, open: bool) {
    if !open {
        if node.display != Display::None { node.display = Display::None; }
        return;
    }
    let point = (position - view.center) * view.zoom * size / Vec2::new(W as f32, H as f32) + size / 2.;
    let display = if point.x >= 12. && point.y >= 12. && point.x < size.x - 12. && point.y < size.y - 12. { Display::Flex } else { Display::None };
    let (left, top) = (Val::Px(point.x - 12.), Val::Px(point.y - 12.));
    if node.display != display { node.display = display; }
    if node.left != left { node.left = left; }
    if node.top != top { node.top = top; }
}
fn remote_avatars(mut commands: Commands, game: Res<Session>, client: Res<Client>, view: Res<MapView>, assets: Res<AssetServer>, nodes: MapNodes, mut avatars: Query<(Entity, &mut RemoteAvatar, &mut Node, &mut ImageNode)>) {
    let Ok(frame) = nodes.frame.single() else { return; };
    let Ok(image) = nodes.image.single() else { return; };
    let size = image.size() * image.inverse_scale_factor();
    for (entity, mut marker, mut node, mut image) in &mut avatars {
        let player = client.shared_map_players.iter().find(|p| p.id == marker.id && p.id != client.id && game.rules.share_map);
        let Some(player) = player else { commands.entity(entity).despawn(); continue; };
        position_avatar(&mut node, Vec2::new(player.x, player.z), size, &view, game.map_open);
        if marker.skin != player.skin {
            *image = sc_ui_hud::ui::frontend::avatar_head(sc_ui_hud::ui::frontend::avatar_head_texture(&assets, &player.skin), 24.).0;
            marker.skin.clone_from(&player.skin);
        }
    }
    if game.rules.share_map {
        for player in &client.shared_map_players {
            if player.id == client.id || avatars.iter().any(|(_, marker, _, _)| marker.id == player.id) { continue; }
            commands.entity(frame).with_children(|p| {
                let (image, mut node) = sc_ui_hud::ui::frontend::avatar_head(sc_ui_hud::ui::frontend::avatar_head_texture(&assets, &player.skin), 24.);
                node.position_type = PositionType::Absolute;
                position_avatar(&mut node, Vec2::new(player.x, player.z), size, &view, game.map_open);
                p.spawn((RemoteAvatar { id: player.id, skin: player.skin.clone() }, image, node));
            });
        }
    }
}

fn update(mut game: ResMut<Session>, client: Res<Client>, mut view: ResMut<MapView>, panels: Query<&sc_ui_hud::ui::panel_motion::Motion, With<Panel>>) {
    if game.map_open && (!game.playing || !sc_ui_hud::survival_hud::available(&game)) { game.map_open = false; }
    if !game.started || view.world != Some(client.world_id) {
        if view.world.is_some() { view.seed_bg.clear(); view.last_view = None; view.seed_view = None; view.chunks_covered_all = false; }
        view.world = None;
    }
    let pos = client.avatar.map(|a| Vec2::new(a.eye.x, a.eye.z)).unwrap_or_default();
    if game.map_open && (!panels.single().is_ok_and(|panel| panel.open) || view.world != Some(client.world_id)) {
        view.center = pos; view.world = Some(client.world_id); view.overlay_dirty = true;
    }
}

type AvatarNodes<'w, 's> = Query<'w, 's, (&'static mut Node, &'static mut ImageNode), (With<Avatar>, Without<Panel>)>;
fn update_ui(game: Res<Session>, client: Res<Client>, assets: Res<AssetServer>, mut view: ResMut<MapView>, mut panels: Query<&mut sc_ui_hud::ui::panel_motion::Motion, With<Panel>>, mut avatars: AvatarNodes, image: Query<&ComputedNode, With<MapImage>>) {
    let open = game.map_open;
    let pos = client.avatar.map(|a| Vec2::new(a.eye.x, a.eye.z)).unwrap_or_default();
    for mut motion in &mut panels { if motion.open != open { motion.open = open; } }
    if let Ok(size) = image.single() {
        let size = size.size() * size.inverse_scale_factor();
        for (mut node, mut image) in &mut avatars {
            position_avatar(&mut node, pos, size, &view, open);
            if open && (view.avatar_skin != game.player_skin || image.image == Handle::default()) {
                *image = sc_ui_hud::ui::frontend::avatar_head(sc_ui_hud::ui::frontend::avatar_head_texture(&assets, &game.player_skin), 24.).0;
                view.avatar_skin.clone_from(&game.player_skin);
            }
        }
    }
}

fn input(game: Res<Session>, mut view: ResMut<MapView>, mut wheel: MessageReader<MouseWheel>, buttons: Res<ButtonInput<MouseButton>>, windows: Query<&Window>, touches: Res<Touches>, image: Query<(&ComputedNode, &UiGlobalTransform), With<MapImage>>) {
    if !game.map_open { wheel.clear(); view.drag = None; view.pinch = None; return; }
    let (Ok(window), Ok((node, transform))) = (windows.single(), image.single()) else { return; };
    let Some(inverse) = transform.try_inverse() else { return; };
    let size = node.size();
    let local = |point: Vec2| inverse.transform_point2(point * window.scale_factor());
    let inside = |point: Vec2| local(point).abs().cmple(size / 2.).all();
    let cursor = window.cursor_position();
    for event in wheel.read() {
        if cursor.is_some_and(inside) { view.zoom = (view.zoom * (event.y * 0.15).exp()).clamp(0.0625, 16.); }
    }
    let fingers: Vec<_> = touches.iter().map(bevy::input::touch::Touch::position).collect();
    if fingers.len() >= 2 {
        if view.pinch.is_some() || (touches.iter_just_pressed().next().is_some() && (view.drag.is_some() || touches.iter_just_pressed().count() >= 2) && fingers.iter().take(2).all(|&p| inside(p))) {
            let distance = local(fingers[0]).distance(local(fingers[1]));
            if let Some(previous) = view.pinch && previous > 0. { view.zoom = (view.zoom * distance / previous).clamp(0.0625, 16.); }
            view.pinch = Some(distance);
        }
        view.drag = None;
    } else {
        view.pinch = None;
        let point = if fingers.len() == 1 { Some(fingers[0]) } else if buttons.pressed(MouseButton::Left) { cursor } else { None };
        let starting = if fingers.len() == 1 { touches.iter_just_pressed().next().is_some() } else { buttons.just_pressed(MouseButton::Left) };
        let point = point.filter(|&p| view.drag.is_some() || (starting && inside(p))).map(local);
        if let (Some(point), Some(previous)) = (point, view.drag) && size.x > 0. && size.y > 0. {
            let zoom = view.zoom; view.center -= (point - previous) * Vec2::new(W as f32, H as f32) / size / zoom;
        }
        view.drag = point;
    }
}

#[expect(clippy::too_many_arguments, reason = "worldmap draw reads world state, atlas, image asset, and profile flag")]
fn draw(game: Res<Session>, mut view: ResMut<MapView>, client: Res<Client>, terrain: Res<Terrain>, mut cache: ResMut<SurfaceCache>, atlas: Option<Res<WorldAtlas>>, mut images: ResMut<Assets<Image>>, mut profile: Local<Option<bool>>) {
    let Some(atlas) = atlas else { return; };
    if atlas.is_changed() { view.seed_bg.clear(); view.last_view = None; view.seed_view = None; view.chunks_covered_all = false; }
    if !game.map_open { return; }
    let continent = terrain.continent();
    if view.geography.as_ref().is_none_or(|(seed, settings, _)| *seed != terrain.seed || *settings != continent) {
        view.seed_bg.clear(); view.last_view = None; view.seed_view = None; view.chunks_covered_all = false;
        view.geography = Some((terrain.seed, continent, sc_core::noise::Geography::new(terrain.seed, continent)));
    }
    let view_shift = view.last_view
        .filter(|&(_, zoom, seed, flat)| zoom == view.zoom && seed == client.seed_terrain_available && flat == terrain.flat)
        .map(|(center, _, _, _)| ((view.center - center) * view.zoom).round().as_ivec2());
    let view_dirty = view_shift != Some(IVec2::ZERO);
    let center = match (view_shift.filter(|s| s.x.unsigned_abs() < W && s.y.unsigned_abs() < H), view.last_view) {
        (Some(s), Some((prev, _, _, _))) => prev + s.as_vec2() / view.zoom,
        _ => view.center,
    };
    let in_view_chunks = !view_dirty && !view.overlay_dirty && !cache.dirty_chunks.is_empty() && {
        let cx0 = (world_coord(0, center.x, W, view.zoom).floor() as i32).div_euclid(16);
        let cx1 = (world_coord(W - 1, center.x, W, view.zoom).floor() as i32).div_euclid(16);
        let cz0 = (world_coord(0, center.y, H, view.zoom).floor() as i32).div_euclid(16);
        let cz1 = (world_coord(H - 1, center.y, H, view.zoom).floor() as i32).div_euclid(16);
        cache.dirty_chunks.iter().any(|k| (cx0..=cx1).contains(&k.x) && (cz0..=cz1).contains(&k.y))
    };
    view.overlay_dirty |= in_view_chunks;
    if !cache.dirty_chunks.is_empty() { cache.dirty_chunks.clear(); }
    let visits_revision = client.visits.revision;
    let overlay_dirty = view.overlay_dirty || (!view.chunks_covered_all && visits_revision != view.visits_revision);
    if !view_dirty && !overlay_dirty { return; }
    let Some(mut image) = images.get_mut(&view.image) else { return; };
    let Some(data) = image.data.as_mut() else { return; };
    let view = &mut *view;
    let Some((_, _, geo)) = view.geography.as_ref() else { return; };
    let start = (*profile.get_or_insert_with(|| std::env::var_os("SC_WORLDMAP_PROFILE").is_some())).then(bevy::platform::time::Instant::now);
    let input = RenderInput { geo, flat: terrain.flat, seed_available: client.seed_terrain_available, tiles: &terrain.tiles, chunks: &cache.chunks, current: &client.visits.current, visible: &client.visits.visible, pixels: &atlas.source_pixels, averages: atlas.averages(), center, zoom: view.zoom };
    let (tiles_drawn, remaining, chunks_covered_all) = render_overlay(&input, data);
    let seed_calls = if remaining > 0 {
        let seed_shift = view.seed_view
            .filter(|&(_, zoom, seed, flat)| !view.seed_bg.is_empty() && zoom == view.zoom && seed == client.seed_terrain_available && flat == terrain.flat)
            .map(|(prev, _, _, _)| ((center - prev) * view.zoom).round().as_ivec2());
        let calls = if seed_shift != Some(IVec2::ZERO) {
            let calls = render_seed_bg(&input, &mut view.seed_bg, seed_shift.filter(|s| s.x.unsigned_abs() < W && s.y.unsigned_abs() < H));
            view.seed_view = Some((center, view.zoom, client.seed_terrain_available, terrain.flat));
            calls
        } else { 0 };
        fill_empty_from_seed(data, &view.seed_bg);
        calls
    } else { 0 };
    view.last_view = Some((center, view.zoom, client.seed_terrain_available, terrain.flat));
    view.chunks_covered_all = chunks_covered_all;
    view.visits_revision = visits_revision;
    view.overlay_dirty = false;
    if let Some(start) = start { eprintln!("worldmap draw: zoom={:.3} ms={:.2} seed_calls={} tiles={}", view.zoom, start.elapsed().as_secs_f64() * 1000., seed_calls, tiles_drawn); }
}

pub struct RenderInput<'a> {
    pub geo: &'a sc_core::noise::Geography,
    pub flat: bool,
    pub seed_available: bool,
    pub tiles: &'a [u8; 1024],
    pub chunks: &'a std::collections::HashMap<IVec2, Box<[Option<crate::Surface>; 256]>>,
    pub current: &'a sc_client::visits::Tiles,
    pub visible: &'a sc_client::visits::Tiles,
    pub pixels: &'a [u8],
    pub averages: &'a [Vec3],
    pub center: Vec2,
    pub zoom: f32,
}

#[derive(Default)]
pub struct RenderStats { pub seed_calls: usize, pub tiles_drawn: usize }

pub fn render_map(input: &RenderInput<'_>, data: &mut [u8], seed_bg: &mut Vec<u8>) -> RenderStats {
    let (tiles_drawn, remaining, _) = render_overlay(input, data);
    let seed_calls = if remaining > 0 {
        let calls = if seed_bg.is_empty() { render_seed_bg(input, seed_bg, None) } else { 0 };
        fill_empty_from_seed(data, seed_bg);
        calls
    } else { 0 };
    RenderStats { seed_calls, tiles_drawn }
}

fn fill_empty_from_seed(data: &mut [u8], seed_bg: &[u8]) {
    for (dst, src) in data.chunks_exact_mut(4).zip(seed_bg.chunks_exact(4)) {
        if dst[3] == 0 { dst.copy_from_slice(src); }
    }
}

#[inline]
fn world_coord(px: u32, center: f32, dim: u32, zoom: f32) -> f32 {
    center + (px as f32 - dim as f32 / 2.) / zoom
}

fn pixel_span(lo: i32, hi: i32, center: f32, dim: u32, zoom: f32) -> Range<u32> {
    let half = dim as f32 / 2.;
    let mut a = ((lo as f32 - center) * zoom + half).floor().clamp(0., dim as f32) as u32;
    let mut b = ((hi as f32 - center) * zoom + half).ceil().clamp(0., dim as f32) as u32;
    let cell = |px: u32| world_coord(px, center, dim, zoom).floor() as i32;
    while a > 0 && cell(a - 1) >= lo { a -= 1; }
    while a < b && cell(a) < lo { a += 1; }
    while b < dim && cell(b) < hi { b += 1; }
    while b > a && cell(b - 1) >= hi { b -= 1; }
    a..b
}

fn shade(input: &RenderInput<'_>, sample: horizon::Sample, light: Option<u8>, known: bool) -> (usize, [u8; 3], f32, [u8; 3]) {
    let top = sample.top_value();
    let slot = sc_render::render::face_slot(input.tiles, top, 4) as usize;
    let (t, h) = terrain::unpack_climate(sample.climate);
    let tint = terrain::tint_srgb((top & 1023) as u16, t, h, sample.height as i32, true);
    let brightness = if known { 1. } else { 0.62 } * light.map_or(1., |n| (n as f32 / 15.).clamp(0.15, 1.));
    let base = input.averages.get(slot).map_or([0; 3], |c| [(c.x * 255.) as u8, (c.y * 255.) as u8, (c.z * 255.) as u8]);
    (slot, tint, brightness, base)
}

#[inline]
fn rgba_of(base: [u8; 3], tint: [u8; 3], brightness: f32) -> [u8; 4] {
    let scale = brightness / 255.;
    [(base[0] as f32 * tint[0] as f32 * scale).clamp(0., 255.) as u8, (base[1] as f32 * tint[1] as f32 * scale).clamp(0., 255.) as u8, (base[2] as f32 * tint[2] as f32 * scale).clamp(0., 255.) as u8, 255]
}

fn write_span(input: &RenderInput<'_>, data: &mut [u8], y: u32, xs: Range<u32>, shaded: (usize, [u8; 3], f32, [u8; 3]), atlas_width: usize, mut remaining: Option<&mut usize>) {
    let (slot, tint, brightness, base) = shaded;
    if input.zoom >= 2. && atlas_width >= 16 {
        let tile = atlas_width / 16;
        let py = world_coord(y, input.center.y, H, input.zoom);
        let row_base = (slot / 16 * tile + (((py - py.floor()) * tile as f32) as usize).min(tile - 1)) * atlas_width * 4;
        let slot_x = slot % 16 * tile;
        for x in xs {
            let offset = ((y * W + x) * 4) as usize;
            if let Some(rem) = remaining.as_deref_mut() {
                if data[offset + 3] != 0 { continue; }
                *rem -= 1;
            }
            let px = world_coord(x, input.center.x, W, input.zoom);
            let tx = slot_x + (((px - px.floor()) * tile as f32) as usize).min(tile - 1);
            let mut color = base;
            if let Some(texel) = input.pixels.get(row_base + tx * 4..row_base + tx * 4 + 3) { color.copy_from_slice(texel); }
            data[offset..offset + 4].copy_from_slice(&rgba_of(color, tint, brightness));
        }
    } else {
        let rgba = rgba_of(base, tint, brightness);
        for x in xs {
            let offset = ((y * W + x) * 4) as usize;
            if let Some(rem) = remaining.as_deref_mut() {
                if data[offset + 3] != 0 { continue; }
                *rem -= 1;
            }
            data[offset..offset + 4].copy_from_slice(&rgba);
        }
    }
}

fn render_seed_bg(input: &RenderInput<'_>, seed_bg: &mut Vec<u8>, shift: Option<IVec2>) -> usize {
    let expected = (W * H * 4) as usize;
    let shift = shift.filter(|_| seed_bg.len() == expected);
    if seed_bg.len() != expected { seed_bg.resize(expected, 255); }
    if !input.seed_available {
        if shift.is_none() { for px in seed_bg.chunks_exact_mut(4) { px.copy_from_slice(&EMPTY_RGBA); } }
        return 0;
    }
    let (left, top, right, bottom) = if let Some(shift) = shift {
        let (left, top) = ((-shift.x).max(0) as u32, (-shift.y).max(0) as u32);
        let (right, bottom) = ((W as i32 - shift.x.max(0)) as u32, (H as i32 - shift.y.max(0)) as u32);
        for row in 0..bottom - top {
            let y = if shift.y >= 0 { top + row } else { bottom - 1 - row };
            let src = (((y as i32 + shift.y) as u32 * W + (left as i32 + shift.x) as u32) * 4) as usize;
            let dst = ((y * W + left) * 4) as usize;
            seed_bg.copy_within(src..src + ((right - left) * 4) as usize, dst);
        }
        (left, top, right, bottom)
    } else { (0, 0, 0, 0) };
    let atlas_width = (input.pixels.len() / 4).isqrt();
    let mut seed_calls = 0;
    if input.zoom > 1. {
        let cx0 = world_coord(0, input.center.x, W, input.zoom).floor() as i32;
        let cx1 = world_coord(W - 1, input.center.x, W, input.zoom).floor() as i32;
        let cz0 = world_coord(0, input.center.y, H, input.zoom).floor() as i32;
        let cz1 = world_coord(H - 1, input.center.y, H, input.zoom).floor() as i32;
        for cz in cz0..=cz1 {
            let ys = pixel_span(cz, cz + 1, input.center.y, H, input.zoom);
            if ys.is_empty() { continue; }
            for cx in cx0..=cx1 {
                let xs = pixel_span(cx, cx + 1, input.center.x, W, input.zoom);
                if xs.is_empty() || (ys.start >= top && ys.end <= bottom && xs.start >= left && xs.end <= right) { continue; }
                seed_calls += 1;
                let shaded = shade(input, horizon::sample(input.geo, input.flat, IVec2::new(cx, cz)), None, false);
                for y in ys.clone() {
                    if y >= top && y < bottom {
                        if xs.start < left { write_span(input, seed_bg, y, xs.start..xs.end.min(left), shaded, atlas_width, None); }
                        if xs.end > right { write_span(input, seed_bg, y, xs.start.max(right)..xs.end, shaded, atlas_width, None); }
                    } else { write_span(input, seed_bg, y, xs.clone(), shaded, atlas_width, None); }
                }
            }
        }
    } else {
        let fill_row = |y: u32, row: &mut [u8]| -> usize {
            let cz = world_coord(y, input.center.y, H, input.zoom).floor() as i32;
            let (a, b) = if y >= top && y < bottom { (left, right) } else { (W, W) };
            let mut calls = 0;
            for x in (0..a).chain(b..W) {
                let cx = world_coord(x, input.center.x, W, input.zoom).floor() as i32;
                calls += 1;
                let (_, tint, brightness, base) = shade(input, horizon::sample(input.geo, input.flat, IVec2::new(cx, cz)), None, false);
                let o = (x * 4) as usize;
                row[o..o + 4].copy_from_slice(&rgba_of(base, tint, brightness));
            }
            calls
        };
        let row_bytes = (W * 4) as usize;
        if shift.is_none() && let Some(pool) = bevy::tasks::ComputeTaskPool::try_get() {
            use bevy::tasks::ParallelSliceMut;
            seed_bg.par_chunk_map_mut(pool, row_bytes, |y, row| { fill_row(y as u32, row); });
            seed_calls += (W * H) as usize;
        } else {
            for (y, row) in seed_bg.chunks_exact_mut(row_bytes).enumerate() { seed_calls += fill_row(y as u32, row); }
        }
    }
    seed_calls
}

fn tile_bounds(input: &RenderInput<'_>, origin: IVec2, step: i32) -> Option<(Range<u32>, Range<u32>)> {
    let span = 16 * step;
    let xs = pixel_span(origin.x, origin.x + span, input.center.x, W, input.zoom);
    let ys = pixel_span(origin.y, origin.y + span, input.center.y, H, input.zoom);
    (!xs.is_empty() && !ys.is_empty()).then_some((xs, ys))
}

#[expect(clippy::too_many_arguments, reason = "tile rasterizer takes bounds, atlas width, remaining pixel count, and surface lookup")]
fn draw_tile_clipped(input: &RenderInput<'_>, data: &mut [u8], origin: IVec2, step: i32, (xs, ys): (Range<u32>, Range<u32>), atlas_width: usize, remaining: &mut usize, mut surface_at: impl FnMut(usize) -> Option<crate::Surface>) {
    if *remaining == 0 { return; }
    if input.zoom * step as f32 <= 1. {
        for y in ys {
            let gz = (world_coord(y, input.center.y, H, input.zoom).floor() as i32 - origin.y).div_euclid(step);
            for x in xs.clone() {
                let offset = ((y * W + x) * 4) as usize;
                if data[offset + 3] != 0 { continue; }
                let gx = (world_coord(x, input.center.x, W, input.zoom).floor() as i32 - origin.x).div_euclid(step);
                if let Some(surface) = surface_at((gx + 16 * gz) as usize) {
                    let (_, tint, brightness, base) = shade(input, surface.sample, surface.light, true);
                    data[offset..offset + 4].copy_from_slice(&rgba_of(base, tint, brightness));
                    *remaining -= 1;
                    if *remaining == 0 { return; }
                }
            }
        }
    } else {
        let gx0 = (world_coord(xs.start, input.center.x, W, input.zoom).floor() as i32 - origin.x).div_euclid(step).clamp(0, 15);
        let gx1 = (world_coord(xs.end - 1, input.center.x, W, input.zoom).floor() as i32 - origin.x).div_euclid(step).clamp(0, 15);
        let gz0 = (world_coord(ys.start, input.center.y, H, input.zoom).floor() as i32 - origin.y).div_euclid(step).clamp(0, 15);
        let gz1 = (world_coord(ys.end - 1, input.center.y, H, input.zoom).floor() as i32 - origin.y).div_euclid(step).clamp(0, 15);
        for gz in gz0..=gz1 {
            let cys = pixel_span(origin.y + gz * step, origin.y + (gz + 1) * step, input.center.y, H, input.zoom);
            if cys.is_empty() { continue; }
            for gx in gx0..=gx1 {
                let Some(surface) = surface_at((gx + 16 * gz) as usize) else { continue; };
                let cxs = pixel_span(origin.x + gx * step, origin.x + (gx + 1) * step, input.center.x, W, input.zoom);
                if cxs.is_empty() || !cys.clone().any(|y| cxs.clone().any(|x| data[((y * W + x) * 4 + 3) as usize] == 0)) { continue; }
                let shaded = shade(input, surface.sample, surface.light, true);
                for y in cys.clone() { write_span(input, data, y, cxs.clone(), shaded, atlas_width, Some(remaining)); }
                if *remaining == 0 { return; }
            }
        }
    }
}

fn draw_visit(input: &RenderInput<'_>, data: &mut [u8], tile: &horizon::Tile, bounds: (Range<u32>, Range<u32>), atlas_width: usize, remaining: &mut usize) {
    draw_tile_clipped(input, data, tile.key.origin(), i32::from(tile.key.step), bounds, atlas_width, remaining, |i| tile.samples.top(i).map(|sample| crate::Surface { sample, light: None }));
}

fn render_overlay(input: &RenderInput<'_>, data: &mut [u8]) -> (usize, usize, bool) {
    data.fill(0);
    let mut remaining = (W * H) as usize;
    let atlas_width = (input.pixels.len() / 4).isqrt();
    let mut tiles_drawn = 0;
    for (&key, columns) in input.chunks {
        if let Some(bounds) = tile_bounds(input, key * 16, 1) {
            draw_tile_clipped(input, data, key * 16, 1, bounds, atlas_width, &mut remaining, |i| columns[i]);
            tiles_drawn += 1;
            if remaining == 0 { return (tiles_drawn, 0, true); }
        }
    }
    for tile in input.current.values() {
        if let Some(bounds) = tile_bounds(input, tile.key.origin(), i32::from(tile.key.step)) {
            draw_visit(input, data, tile, bounds, atlas_width, &mut remaining);
            tiles_drawn += 1;
            if remaining == 0 { return (tiles_drawn, 0, false); }
        }
    }
    let mut visible: Vec<_> = input.visible.values().filter_map(|tile| tile_bounds(input, tile.key.origin(), i32::from(tile.key.step)).map(|bounds| (tile, bounds))).collect();
    visible.sort_unstable_by_key(|(tile, _)| tile.key.step);
    for (tile, bounds) in visible {
        draw_visit(input, data, tile, bounds, atlas_width, &mut remaining);
        tiles_drawn += 1;
        if remaining == 0 { break; }
    }
    (tiles_drawn, remaining, false)
}

#[cfg(test)]
#[test]
fn overlay_priority_and_shift_match_full_render() {
    use std::{collections::HashMap, sync::Arc};
    let geo = sc_core::noise::Geography::new(7, Default::default());
    let mut tiles = [0u8; 1024];
    tiles[2] = 2; tiles[3] = 3; tiles[4] = 4;
    let averages: Vec<_> = (0..256).map(|i| Vec3::new(i as f32 / 10., 0.5, 0.25)).collect();
    let mut chunk = sc_world::terrain::Chunk::empty();
    chunk.set(15, 50, 15, 3);
    let key = horizon::TileKey::at(IVec2::splat(-1), 1);
    let visible = HashMap::from([(key, Arc::new(horizon::Tile { key, revision: 1, samples: horizon::Samples::from_chunk(&chunk) }))]);
    chunk.set(15, 60, 15, 4);
    let current = HashMap::from([(key, Arc::new(horizon::Tile { key, revision: 2, samples: horizon::Samples::from_chunk(&chunk) }))]);
    let mut cols = Box::new([None; 256]);
    cols[255] = Some(crate::Surface { sample: horizon::Sample { block_value: 2, height: 70, climate: 0, cover: horizon::Cover::None }, light: Some(15) });
    let chunks = HashMap::from([(IVec2::splat(-1), cols)]);
    for zoom in [0.37, 1.73, 3.5] {
        let input = RenderInput { geo: &geo, flat: false, seed_available: true, tiles: &tiles, chunks: &chunks, current: &current, visible: &visible, pixels: &[], averages: &averages, center: Vec2::splat(-0.5), zoom };
        let (mut full, mut shifted, shift) = (Vec::new(), Vec::new(), IVec2::new(3, -2));
        render_seed_bg(&input, &mut full, None);
        render_seed_bg(&RenderInput { center: input.center - shift.as_vec2() / zoom, ..input }, &mut shifted, None);
        render_seed_bg(&input, &mut shifted, Some(shift));
        assert_eq!(full, shifted, "diagonal shift mismatch at zoom={zoom}");
        let mut out = vec![0; (W * H * 4) as usize];
        let (px, py) = (pixel_span(-1, 0, input.center.x, W, zoom), pixel_span(-1, 0, input.center.y, H, zoom));
        let sample_px = |buf: &[u8]| buf[((py.start * W + px.start) * 4) as usize..][..4].to_vec();
        render_map(&input, &mut out, &mut full);
        let chunk_rgba = sample_px(&out);
        let no_chunks = RenderInput { chunks: &HashMap::new(), ..input };
        render_map(&no_chunks, &mut out, &mut full);
        let current_rgba = sample_px(&out);
        render_map(&RenderInput { current: &HashMap::new(), ..no_chunks }, &mut out, &mut full);
        let visible_rgba = sample_px(&out);
        assert_ne!(chunk_rgba, current_rgba);
        assert_ne!(current_rgba, visible_rgba);
        assert_eq!(chunk_rgba, rgba_of(shade(&input, chunks[&IVec2::splat(-1)][255].unwrap().sample, Some(15), true).3, [255; 3], 1.));
    }
}
