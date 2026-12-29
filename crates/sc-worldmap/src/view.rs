use bevy::{asset::RenderAssetUsages, image::ImageSampler, input::{mouse::MouseWheel, touch::Touches}, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use sc_client::{client::Client, Session};
use sc_render::world_texture::WorldAtlas;
use sc_world::{horizon, terrain::{self, Terrain}};
use std::{collections::HashMap, ops::Range};
use crate::SurfaceCache;
#[path = "relief.rs"]
mod relief;
use relief::{Cell, Swatch};

const W: u32 = 512;
const H: u32 = 320;
const SEED_TILE: i32 = 32;
type SeedTile = Box<[Swatch]>;
const SEED_CACHE_MAX_TILES: usize = 4096;
const EMPTY_RGBA: [u8; 4] = [35, 35, 31, 255];

type SeedTileKey = (IVec2, u8);

#[derive(Default)]
pub struct SeedCache {
    tiles: HashMap<SeedTileKey, (u64, SeedTile)>,
    tick: u64,
    frame: Vec<Cell>,
}

impl SeedCache {
    pub fn clear(&mut self) {
        self.tiles.clear();
        self.tick = 0;
    }

    fn touch(&mut self, key: SeedTileKey) -> Option<&[Swatch]> {
        let entry = self.tiles.get_mut(&key)?;
        self.tick += 1;
        entry.0 = self.tick;
        Some(&entry.1)
    }

    fn insert_and_evict(&mut self, generated: Vec<(SeedTileKey, SeedTile)>) {
        for (key, pixels) in generated {
            self.tick += 1;
            self.tiles.insert(key, (self.tick, pixels));
        }
        if self.tiles.len() <= SEED_CACHE_MAX_TILES { return; }
        let drop_count = self.tiles.len() - SEED_CACHE_MAX_TILES * 3 / 4;
        let mut ticks: Vec<u64> = self.tiles.values().map(|(t, _)| *t).collect();
        let (_, &mut cutoff, _) = ticks.select_nth_unstable(drop_count);
        self.tiles.retain(|_, (t, _)| *t >= cutoff);
    }
}

#[derive(Resource)]
struct MapView {
    center: Vec2,
    zoom: f32,
    image: Handle<Image>,
    overlay_dirty: bool,
    chunks_covered_all: bool,
    seed_cache: SeedCache,
    last_view: Option<(Vec2, f32, bool, bool, u8)>,
    tile_revisions: (u64, u64),
    world: Option<super::CacheKey>,
    drag: Option<Vec2>,
    pinch: Option<f32>,
    avatar_skin: String,
}

impl MapView {
    fn invalidate(&mut self) {
        self.seed_cache.clear();
        self.last_view = None;
        self.chunks_covered_all = false;
    }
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
    app.add_systems(Startup, setup).add_systems(Update, (super::observe, update, update_ui, remote_avatars, input, draw).chain());
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new_fill(Extent3d { width: W, height: H, depth_or_array_layers: 1 }, TextureDimension::D2, &[30, 30, 30, 255], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::nearest();
    let handle = images.add(image);
    commands.insert_resource(MapView { center: Vec2::ZERO, zoom: 2., image: handle.clone(), overlay_dirty: true, chunks_covered_all: false, seed_cache: SeedCache::default(), last_view: None, tile_revisions: (0, 0), world: None, drag: None, pinch: None, avatar_skin: String::new() });
    let mut root = sc_ui_hud::ui::inventory_panel_root();
    root.padding.left = Val::Px(64.);
    root.padding.right = Val::Px(64.);
    commands.spawn((Panel, sc_ui_hud::ui::panel_motion::Motion::default(), Visibility::Hidden, sc_ui_hud::ui::INVENTORY_PANEL, Pickable::IGNORE, Node { min_width: Val::Px(0.), min_height: Val::Px(0.), ..root })).with_children(|p| {
        p.spawn((Node { width: Val::Px(806.), max_width: Val::Percent(100.), max_height: Val::Percent(100.), min_width: Val::Px(0.), min_height: Val::Px(0.), aspect_ratio: Some(806. / 518.), padding: UiRect::all(Val::Px(12.)), border: UiRect::all(Val::Px(3.)), border_radius: BorderRadius::all(Val::Px(6.)), ..default() }, BorderColor::all(Color::srgb_u8(72, 69, 54)), BackgroundColor(Color::srgb_u8(110, 106, 83)))).with_children(|p| {
        p.spawn((MapFrame, Node { width: Val::Percent(100.), height: Val::Percent(100.), min_width: Val::Px(0.), min_height: Val::Px(0.), border: UiRect::all(Val::Px(4.)), overflow: Overflow::clip(), ..default() }, BorderColor { top: Color::srgb_u8(65, 62, 50), left: Color::srgb_u8(65, 62, 50), right: Color::srgb_u8(157, 150, 119), bottom: Color::srgb_u8(157, 150, 119) }, BackgroundColor(Color::BLACK))).with_children(|p| {
            p.spawn((MapImage, ImageNode { image: handle, image_mode: NodeImageMode::Stretch, ..default() }, Node { position_type: PositionType::Absolute, width: Val::Percent(100.), height: Val::Percent(100.), min_width: Val::Px(0.), min_height: Val::Px(0.), ..default() }));
            p.spawn((Avatar, ImageNode::default(), Node { display: Display::None, position_type: PositionType::Absolute, width: Val::Px(24.), height: Val::Px(24.), ..default() }));
        });
        });
    });
}

#[derive(bevy::ecs::system::SystemParam)]
struct MapNodes<'w, 's> {
    frame: Query<'w, 's, Entity, With<MapFrame>>,
    image: Query<'w, 's, &'static ComputedNode, With<MapImage>>,
}
fn position_avatar(mut node: impl std::ops::DerefMut<Target = Node>, position: Vec2, size: Vec2, view: &MapView, open: bool) {
    let Some(point) = open
        .then(|| (position - view.center) * view.zoom * size / Vec2::new(W as f32, H as f32) + size / 2.)
        .filter(|p| p.x >= 12. && p.y >= 12. && p.x < size.x - 12. && p.y < size.y - 12.)
    else {
        if node.display != Display::None { node.display = Display::None; }
        return;
    };
    let (left, top) = (Val::Px(point.x - 12.), Val::Px(point.y - 12.));
    if node.display != Display::Flex { node.display = Display::Flex; }
    if node.left != left { node.left = left; }
    if node.top != top { node.top = top; }
}
fn remote_avatars(mut commands: Commands, game: Res<Session>, client: Res<Client>, view: Res<MapView>, assets: Res<AssetServer>, nodes: MapNodes, mut avatars: Query<(Entity, &mut RemoteAvatar, &mut Node, &mut ImageNode)>) {
    let Ok(frame) = nodes.frame.single() else { return; };
    let Ok(image) = nodes.image.single() else { return; };
    let size = image.size() * image.inverse_scale_factor();
    for (entity, mut marker, node, mut image) in &mut avatars {
        let player = client.shared_map_players.iter().find(|p| p.id == marker.id && p.id != client.id && game.rules.share_map);
        let Some(player) = player else { commands.entity(entity).despawn(); continue; };
        position_avatar(node, Vec2::new(player.x, player.z), size, &view, game.map_open);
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

fn update(mut game: ResMut<Session>, cache: Res<SurfaceCache>, client: Res<Client>, mut view: ResMut<MapView>, panels: Query<&sc_ui_hud::ui::panel_motion::Motion, With<Panel>>) {
    if game.map_open && (!game.playing || !sc_ui_hud::survival_hud::available(&game)) { game.map_open = false; }
    let changed = view.world != cache.world;
    if changed {
        view.invalidate();
        view.world = cache.world;
    }
    let pos = client.avatar.map(|a| Vec2::new(a.eye.x, a.eye.z)).unwrap_or_default();
    if game.map_open && (!panels.single().is_ok_and(|panel| panel.open) || changed) {
        view.center = pos; view.overlay_dirty = true;
    }
}

type AvatarNodes<'w, 's> = Query<'w, 's, (&'static mut Node, &'static mut ImageNode), (With<Avatar>, Without<Panel>)>;
fn update_ui(game: Res<Session>, client: Res<Client>, assets: Res<AssetServer>, mut view: ResMut<MapView>, mut panels: Query<&mut sc_ui_hud::ui::panel_motion::Motion, With<Panel>>, mut avatars: AvatarNodes, image: Query<&ComputedNode, With<MapImage>>) {
    let open = game.map_open;
    let pos = client.avatar.map(|a| Vec2::new(a.eye.x, a.eye.z)).unwrap_or_default();
    for mut motion in &mut panels { if motion.open != open { motion.open = open; } }
    if let Ok(size) = image.single() {
        let size = size.size() * size.inverse_scale_factor();
        for (node, mut image) in &mut avatars {
            position_avatar(node, pos, size, &view, open);
            if open && (view.avatar_skin != game.player_skin || image.image == Handle::default()) {
                *image = sc_ui_hud::ui::frontend::avatar_head(sc_ui_hud::ui::frontend::avatar_head_texture(&assets, &game.player_skin), 24.).0;
                view.avatar_skin.clone_from(&game.player_skin);
            }
        }
    }
}

fn input(game: Res<Session>, mut view: ResMut<MapView>, mut wheel: MessageReader<MouseWheel>, buttons: Res<ButtonInput<MouseButton>>, windows: Query<&Window>, touches: Res<Touches>, image: Query<(&ComputedNode, &UiGlobalTransform), With<MapImage>>) {
    if !game.map_open {
        wheel.clear();
        if view.drag.is_some() || view.pinch.is_some() { view.drag = None; view.pinch = None; }
        return;
    }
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
    if atlas.is_changed() { view.invalidate(); }
    if !game.map_open { return; }
    let sky_light = sc_world::lighting::sky(terrain.environment.sky, terrain.environment.moon);
    let view_shift = view.last_view
        .filter(|&(_, zoom, seed, flat, sky)| zoom == view.zoom && seed == client.seed_terrain_available && flat == terrain.flat && sky == sky_light)
        .map(|(center, _, _, _, _)| ((view.center - center) * view.zoom).round().as_ivec2());
    let view_dirty = view_shift != Some(IVec2::ZERO);
    let shift = view_shift.filter(|s| s.x.unsigned_abs() < W && s.y.unsigned_abs() < H);
    let center = match (shift, view.last_view) {
        (Some(s), Some((prev, _, _, _, _))) => prev + s.as_vec2() / view.zoom,
        _ => view.center,
    };
    let in_view_chunks = !view.overlay_dirty && !cache.dirty_chunks.is_empty() && {
        let cx0 = (world_coord(0, center.x, W, view.zoom).floor() as i32).div_euclid(16);
        let cx1 = (world_coord(W - 1, center.x, W, view.zoom).floor() as i32).div_euclid(16);
        let cz0 = (world_coord(0, center.y, H, view.zoom).floor() as i32).div_euclid(16);
        let cz1 = (world_coord(H - 1, center.y, H, view.zoom).floor() as i32).div_euclid(16);
        cache.dirty_chunks.iter().any(|k| (cx0..=cx1).contains(&k.x) && (cz0..=cz1).contains(&k.y))
    };
    if in_view_chunks { view.overlay_dirty = true; }
    if !cache.dirty_chunks.is_empty() { cache.dirty_chunks.clear(); }
    let tile_revisions = (client.visits.revision, client.server_tiles_revision());
    let overlay_dirty = view.overlay_dirty || (!view.chunks_covered_all && tile_revisions != view.tile_revisions);
    if !view_dirty && !overlay_dirty { return; }
    let Some(mut image) = images.get_mut(&view.image) else { return; };
    let Some(data) = image.data.as_mut() else { return; };
    let view = &mut *view;
    let geo = terrain.geography();
    let start = (*profile.get_or_insert_with(|| std::env::var_os("SC_WORLDMAP_PROFILE").is_some())).then(bevy::platform::time::Instant::now);
    let input = RenderInput { geo, flat: terrain.flat, seed_available: client.seed_terrain_available, sky_light, tiles: &terrain.tiles, chunks: &cache.chunks, current: &client.visits.current, server: client.server_tiles(), visible: &client.visits.visible, pixels: &atlas.source_pixels, averages: atlas.averages(), center, zoom: view.zoom };
    let shift = shift.filter(|&delta| !overlay_dirty && view.last_view.is_some_and(|(old, ..)| same_samples(&input, old, delta)));
    let (stats, exposed_chunks_only) = render_frame(&input, data, &mut view.seed_cache, shift);
    view.last_view = Some((center, view.zoom, client.seed_terrain_available, terrain.flat, sky_light));
    view.chunks_covered_all = exposed_chunks_only && (shift.is_none() || view.chunks_covered_all);
    view.tile_revisions = tile_revisions;
    view.overlay_dirty = false;
    if let Some(start) = start { eprintln!("worldmap draw: zoom={:.3} ms={:.2} seed_calls={} tiles={}", view.zoom, start.elapsed().as_secs_f64() * 1000., stats.seed_calls, stats.tiles_drawn); }
}

pub struct RenderInput<'a> {
    pub geo: &'a sc_world::geography::Geography,
    pub flat: bool,
    pub seed_available: bool,
    pub sky_light: u8,
    pub tiles: &'a [u8; 1024],
    pub chunks: &'a std::collections::HashMap<IVec2, Box<[Option<crate::Surface>; 256]>>,
    pub current: &'a sc_client::visits::Tiles,
    pub server: &'a sc_client::visits::Tiles,
    pub visible: &'a sc_client::visits::Tiles,
    pub pixels: &'a [u8],
    pub averages: &'a [Vec3],
    pub center: Vec2,
    pub zoom: f32,
}

#[derive(Default)]
pub struct RenderStats { pub seed_calls: usize, pub tiles_drawn: usize }

pub fn render_map(input: &RenderInput<'_>, data: &mut [u8], seed_cache: &mut SeedCache) -> RenderStats {
    render_frame(input, data, seed_cache, None).0
}

fn texel(coord: f32, size: usize) -> usize {
    (((coord - coord.floor()) * size as f32) as usize).min(size - 1)
}

// Subpixel rounding at a block or texture boundary can change a sample even
// when the intended movement is an exact number of screen pixels.
fn same_samples(input: &RenderInput<'_>, old: Vec2, delta: IVec2) -> bool {
    let tile = if input.zoom < 2. { 1 } else { ((input.pixels.len() / 4).isqrt() / 16).max(1) };
    let aligned = |size: u32, prev: f32, next: f32, shift: i32| {
        let sample = |px, center| {
            let coord = world_coord(px, center, size, input.zoom);
            (coord.floor(), texel(coord, tile))
        };
        ((-shift).max(0)..size as i32 - shift.max(0)).all(|i| sample((i + shift) as u32, prev) == sample(i as u32, next))
    };
    aligned(W, old.x, input.center.x, delta.x) && aligned(H, old.y, input.center.y, delta.y)
}

fn prepare_frame(data: &mut [Cell], rgba: &mut [[u8; 4]], shift: Option<IVec2>) -> ((u32, u32, u32, u32), usize) {
    let Some(shift) = shift else {
        data.fill(Cell::default());
        return ((0, 0, 0, 0), (W * H) as usize);
    };
    let (left, top) = ((-shift.x).max(0) as u32, (-shift.y).max(0) as u32);
    let (right, bottom) = ((W as i32 - shift.x.max(0)) as u32, (H as i32 - shift.y.max(0)) as u32);
    for row in 0..bottom - top {
        let y = if shift.y >= 0 { top + row } else { bottom - 1 - row };
        let src = ((y as i32 + shift.y) as u32 * W + (left as i32 + shift.x) as u32) as usize;
        let dst = (y * W + left) as usize;
        data.copy_within(src..src + (right - left) as usize, dst);
        rgba.copy_within(src..src + (right - left) as usize, dst);
    }
    for y in 0..H {
        let row = (y * W) as usize;
        if y < top || y >= bottom {
            data[row..row + W as usize].fill(Cell::default());
        } else {
            data[row..row + left as usize].fill(Cell::default());
            data[row + right as usize..row + W as usize].fill(Cell::default());
        }
    }
    ((left, top, right, bottom), (W * H - (right - left) * (bottom - top)) as usize)
}

fn render_frame(input: &RenderInput<'_>, data: &mut [u8], seed_cache: &mut SeedCache, shift: Option<IVec2>) -> (RenderStats, bool) {
    let mut frame = std::mem::take(&mut seed_cache.frame);
    frame.resize((W * H) as usize, Cell::default());
    let rgba = data.as_chunks_mut::<4>().0;
    let (keep, remaining) = prepare_frame(&mut frame, rgba, shift);
    let (tiles_drawn, remaining, chunks_covered_all) = render_overlay(input, &mut frame, keep, remaining);
    let seed_calls = if remaining > 0 { fill_seed_tiles(input, &mut frame, seed_cache, keep) } else { 0 };
    relief::draw(&frame, rgba, input, keep);
    seed_cache.frame = frame;
    (RenderStats { seed_calls, tiles_drawn }, chunks_covered_all)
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

#[inline]
fn light_factor(level: u8) -> f32 {
    (level as f32 / 15.).clamp(0.15, 1.)
}

#[derive(Clone, Copy)]
struct Paint {
    slot: usize,
    tint: [u8; 3],
    light: f32,
    swatch: Swatch,
}

fn shade(input: &RenderInput<'_>, sample: horizon::Sample, light: u8) -> Paint {
    let top = sample.top_value();
    let slot = sc_render::render::face_slot(input.tiles, top, 4) as usize;
    let (t, h) = terrain::unpack_climate(sample.climate);
    let tint = terrain::tint_srgb((top & 1023) as u16, t, h, sample.height as i32, true);
    let base = input.averages.get(slot).map_or([0; 3], |c| [(c.x * 255.) as u8, (c.y * 255.) as u8, (c.z * 255.) as u8]);
    Paint { slot, tint, light: light_factor(light), swatch: Swatch::new(sample, rgb_of(base, tint)) }
}

#[inline]
fn rgb_of(base: [u8; 3], tint: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| (u16::from(base[i]) * u16::from(tint[i]) / 255) as u8)
}

fn write_span(input: &RenderInput<'_>, data: &mut [Cell], y: u32, xs: Range<u32>, shaded: Paint, atlas_width: usize, remaining: &mut usize) {
    let Paint { slot, tint, light, swatch } = shaded;
    if input.zoom >= 2. && atlas_width >= 16 {
        let tile = atlas_width / 16;
        let py = world_coord(y, input.center.y, H, input.zoom);
        let row_base = (slot / 16 * tile + texel(py, tile)) * atlas_width * 4;
        let slot_x = slot % 16 * tile;
        for x in xs {
            let offset = (y * W + x) as usize;
            if data[offset].known() { continue; }
            *remaining -= 1;
            let px = world_coord(x, input.center.x, W, input.zoom);
            let tx = slot_x + texel(px, tile);
            let mut surface = swatch;
            if let Some(texel) = input.pixels.get(row_base + tx * 4..row_base + tx * 4 + 3) { surface.rgb = rgb_of([texel[0], texel[1], texel[2]], tint); }
            data[offset] = surface.lit(light);
        }
    } else {
        let cell = swatch.lit(light);
        for x in xs {
            let offset = (y * W + x) as usize;
            if data[offset].known() { continue; }
            *remaining -= 1;
            data[offset] = cell;
        }
    }
}

fn seed_lod(zoom: f32) -> u8 {
    ((1. / zoom).log2().ceil() as i32).clamp(0, 4) as u8
}

fn generate_seed_tile(input: &RenderInput<'_>, tile_xz: IVec2, step: i32) -> SeedTile {
    let mut buf = Vec::with_capacity((SEED_TILE * SEED_TILE) as usize);
    let origin = tile_xz * (SEED_TILE * step);
    for lz in 0..SEED_TILE {
        let cz = origin.y + lz * step;
        for lx in 0..SEED_TILE {
            let cx = origin.x + lx * step;
            let sample = horizon::sample(input.geo, input.flat, IVec2::new(cx, cz));
            buf.push(shade(input, sample, 15).swatch);
        }
    }
    buf.into_boxed_slice()
}

fn blit_seed_tile(input: &RenderInput<'_>, data: &mut [Cell], origin: IVec2, step: i32, (xs, ys): (Range<u32>, Range<u32>), tile: &[Swatch]) {
    let scale = 0.62 * light_factor(input.sky_light);
    for y in ys {
        let lz = (world_coord(y, input.center.y, H, input.zoom).floor() as i32 - origin.y).div_euclid(step).clamp(0, SEED_TILE - 1) as usize;
        let row = lz * SEED_TILE as usize;
        for x in xs.clone() {
            let o = (y * W + x) as usize;
            if data[o].known() { continue; }
            let lx = (world_coord(x, input.center.x, W, input.zoom).floor() as i32 - origin.x).div_euclid(step).clamp(0, SEED_TILE - 1) as usize;
            data[o] = tile[row + lx].lit(scale);
        }
    }
}

fn fill_seed_tiles(input: &RenderInput<'_>, data: &mut [Cell], cache: &mut SeedCache, keep: (u32, u32, u32, u32)) -> usize {
    if !input.seed_available {
        return 0;
    }
    let lod = seed_lod(input.zoom);
    let step = 1i32 << lod;
    let span = SEED_TILE * step;
    let tx0 = (world_coord(0, input.center.x, W, input.zoom).floor() as i32).div_euclid(span);
    let tx1 = (world_coord(W - 1, input.center.x, W, input.zoom).floor() as i32).div_euclid(span);
    let tz0 = (world_coord(0, input.center.y, H, input.zoom).floor() as i32).div_euclid(span);
    let tz1 = (world_coord(H - 1, input.center.y, H, input.zoom).floor() as i32).div_euclid(span);
    let mut missing = Vec::new();
    for tz in tz0..=tz1 {
        for tx in tx0..=tx1 {
            let tile_xz = IVec2::new(tx, tz);
            let origin = tile_xz * span;
            let Some(bounds) = tile_bounds(input, origin, span, keep) else { continue; };
            if !bounds.1.clone().any(|y| bounds.0.clone().any(|x| !data[(y * W + x) as usize].known())) { continue; }
            if let Some(tile) = cache.touch((tile_xz, lod)) {
                blit_seed_tile(input, data, origin, step, bounds, tile);
            } else {
                missing.push((tile_xz, origin, bounds));
            }
        }
    }
    if missing.is_empty() { return 0; }
    let seed_calls = missing.len() * (SEED_TILE * SEED_TILE) as usize;
    let generated: Vec<_> = if missing.len() > 1 && let Some(pool) = bevy::tasks::ComputeTaskPool::try_get() {
        use bevy::tasks::ParallelSlice;
        missing.par_splat_map(pool, None, |_, chunk| {
            chunk.iter().map(|&(tile_xz, _, _)| ((tile_xz, lod), generate_seed_tile(input, tile_xz, step))).collect::<Vec<_>>()
        }).into_iter().flatten().collect()
    } else {
        missing.iter().map(|&(tile_xz, _, _)| ((tile_xz, lod), generate_seed_tile(input, tile_xz, step))).collect()
    };
    for ((_, origin, bounds), (_, tile)) in missing.iter().zip(&generated) {
        blit_seed_tile(input, data, *origin, step, bounds.clone(), tile);
    }
    cache.insert_and_evict(generated);
    seed_calls
}

fn tile_bounds(input: &RenderInput<'_>, origin: IVec2, span: i32, (left, top, right, bottom): (u32, u32, u32, u32)) -> Option<(Range<u32>, Range<u32>)> {
    let xs = pixel_span(origin.x, origin.x + span, input.center.x, W, input.zoom);
    let ys = pixel_span(origin.y, origin.y + span, input.center.y, H, input.zoom);
    (!xs.is_empty() && !ys.is_empty() && !(xs.start >= left && xs.end <= right && ys.start >= top && ys.end <= bottom)).then_some((xs, ys))
}

#[expect(clippy::too_many_arguments, reason = "tile rasterizer takes bounds, atlas width, remaining pixel count, and surface lookup")]
fn draw_tile_clipped(input: &RenderInput<'_>, data: &mut [Cell], origin: IVec2, step: i32, (xs, ys): (Range<u32>, Range<u32>), atlas_width: usize, remaining: &mut usize, mut surface_at: impl FnMut(usize) -> Option<crate::Surface>) {
    if *remaining == 0 { return; }
    if input.zoom * step as f32 <= 1. {
        for y in ys {
            let gz = (world_coord(y, input.center.y, H, input.zoom).floor() as i32 - origin.y).div_euclid(step);
            for x in xs.clone() {
                let offset = (y * W + x) as usize;
                if data[offset].known() { continue; }
                let gx = (world_coord(x, input.center.x, W, input.zoom).floor() as i32 - origin.x).div_euclid(step);
                if let Some(surface) = surface_at((gx + 16 * gz) as usize) {
                    let paint = shade(input, surface.sample, surface.light.unwrap_or(input.sky_light));
                    data[offset] = paint.swatch.lit(paint.light);
                    *remaining -= 1;
                    if *remaining == 0 { return; }
                }
            }
        }
    } else {
        let spans = |base, center, size| -> [Range<u32>; 16] {
            std::array::from_fn(|i| {
                let lo = base + i as i32 * step;
                pixel_span(lo, lo + step, center, size, input.zoom)
            })
        };
        let columns = spans(origin.x, input.center.x, W);
        for (gz, cys) in spans(origin.y, input.center.y, H).into_iter().enumerate() {
            if cys.is_empty() { continue; }
            for (gx, cxs) in columns.iter().enumerate() {
                if cxs.is_empty() || !cys.clone().any(|y| cxs.clone().any(|x| !data[(y * W + x) as usize].known())) { continue; }
                let Some(surface) = surface_at(gx + 16 * gz) else { continue; };
                let shaded = shade(input, surface.sample, surface.light.unwrap_or(input.sky_light));
                for y in cys.clone() { write_span(input, data, y, cxs.clone(), shaded, atlas_width, remaining); }
                if *remaining == 0 { return; }
            }
        }
    }
}

fn draw_visit(input: &RenderInput<'_>, data: &mut [Cell], tile: &horizon::Tile, bounds: (Range<u32>, Range<u32>), atlas_width: usize, remaining: &mut usize) {
    draw_tile_clipped(input, data, tile.key.origin(), i32::from(tile.key.step), bounds, atlas_width, remaining, |i| tile.samples.top(i).map(|sample| crate::Surface { sample, light: None }));
}

fn render_overlay(input: &RenderInput<'_>, data: &mut [Cell], keep: (u32, u32, u32, u32), mut remaining: usize) -> (usize, usize, bool) {
    if remaining == 0 { return (0, 0, true); }
    let atlas_width = (input.pixels.len() / 4).isqrt();
    let mut tiles_drawn = 0;
    for (&key, columns) in input.chunks {
        if let Some(bounds) = tile_bounds(input, key * 16, 16, keep) {
            draw_tile_clipped(input, data, key * 16, 1, bounds, atlas_width, &mut remaining, |i| columns[i]);
            tiles_drawn += 1;
            if remaining == 0 { return (tiles_drawn, 0, true); }
        }
    }
    for tile in input.current.values() {
        if let Some(bounds) = tile_bounds(input, tile.key.origin(), 16 * i32::from(tile.key.step), keep) {
            draw_visit(input, data, tile, bounds, atlas_width, &mut remaining);
            tiles_drawn += 1;
            if remaining == 0 { return (tiles_drawn, 0, false); }
        }
    }
    let mut tiles: Vec<_> = input.server.values().map(|tile| (tile, 0u8))
        .chain(input.visible.values().map(|tile| (tile, 1u8)))
        .filter_map(|(tile, prio)| tile_bounds(input, tile.key.origin(), 16 * i32::from(tile.key.step), keep).map(|bounds| (tile, prio, bounds)))
        .collect();
    tiles.sort_unstable_by_key(|(tile, prio, _)| (tile.key.step, *prio));
    for (tile, _, bounds) in tiles {
        draw_visit(input, data, tile, bounds, atlas_width, &mut remaining);
        tiles_drawn += 1;
        if remaining == 0 { break; }
    }
    (tiles_drawn, remaining, false)
}

#[cfg(test)]
#[test]
fn overlay_priority_and_seed_cache_work() {
    use std::sync::Arc;
    let geo = sc_world::geography::Geography::new(7, Default::default());
    let mut tiles = [0u8; 1024];
    tiles[2] = 2; tiles[3] = 3; tiles[4] = 4; tiles[5] = 5;
    let averages: Vec<_> = (0..256).map(|i| Vec3::new(i as f32 / 10., 0.5, 0.25)).collect();
    let mut chunk = sc_world::terrain::Chunk::empty();
    chunk.set(15, 50, 15, 3);
    let key = horizon::TileKey::at(IVec2::splat(-1), 1);
    let visible = HashMap::from([(key, Arc::new(horizon::Tile { key, revision: 1, samples: horizon::Samples::from_chunk(&chunk) }))]);
    chunk.set(15, 55, 15, 5);
    let server_fine = HashMap::from([(key, Arc::new(horizon::Tile { key, revision: 2, samples: horizon::Samples::from_chunk(&chunk) }))]);
    let coarse_key = horizon::TileKey::at(IVec2::splat(-1), 2);
    let server_coarse = HashMap::from([(coarse_key, Arc::new(horizon::Tile { key: coarse_key, revision: 2, samples: horizon::Samples::from_chunk(&chunk) }))]);
    chunk.set(15, 60, 15, 4);
    let current = HashMap::from([(key, Arc::new(horizon::Tile { key, revision: 3, samples: horizon::Samples::from_chunk(&chunk) }))]);
    let mut cols = Box::new([None; 256]);
    cols[255] = Some(crate::Surface { sample: horizon::Sample { block_value: 2, height: 70, climate: 0, cover: horizon::Cover::None }, light: Some(15) });
    let chunks = HashMap::from([(IVec2::splat(-1), cols)]);
    let mut cache = SeedCache::default();
    let empty = HashMap::new();
    for zoom in [0.37, 1.73, 3.5] {
        let input = RenderInput { geo: &geo, flat: false, seed_available: true, sky_light: 15, tiles: &tiles, chunks: &chunks, current: &current, server: &empty, visible: &visible, pixels: &[], averages: &averages, center: Vec2::splat(-0.5), zoom };
        let mut out = vec![0; (W * H * 4) as usize];
        let (px, py) = (pixel_span(-1, 0, input.center.x, W, zoom), pixel_span(-1, 0, input.center.y, H, zoom));
        let sample_px = |buf: &[u8]| buf[((py.start * W + px.start) * 4) as usize..][..4].to_vec();
        let first = render_map(&input, &mut out, &mut cache);
        assert!(out.chunks_exact(4).all(|p| p[3] == 255));
        let second = render_map(&input, &mut out, &mut cache);
        assert_eq!(first.seed_calls > 0, zoom != 3.5);
        assert_eq!(second.seed_calls, 0);
        let mut shifted = vec![0; (W * H * 4) as usize];
        for shift in [IVec2::new(3, -2), IVec2::new(-24, 12), IVec2::X, IVec2::NEG_Y] {
            let center = input.center - shift.as_vec2() / zoom;
            render_map(&RenderInput { center, ..input }, &mut shifted, &mut cache);
            render_frame(&input, &mut shifted, &mut cache, Some(shift));
            assert!(out == shifted, "shift mismatch at zoom={zoom}, delta={shift}");
        }
        let chunk_rgba = sample_px(&out);
        let index = (py.start * W + px.start) as usize;
        let cell = cache.frame[index];
        assert_eq!(cell.swatch.height, 70);
        assert_eq!(cell.swatch.rgb, shade(&input, chunks[&IVec2::splat(-1)][255].unwrap().sample, 15).swatch.rgb);
        let no_chunks = RenderInput { chunks: &HashMap::new(), ..input };
        render_map(&no_chunks, &mut out, &mut cache);
        let current_rgba = sample_px(&out);
        assert_eq!(cache.frame[index].swatch.height, 60);
        let visible_only = RenderInput { current: &empty, ..no_chunks };
        render_map(&visible_only, &mut out, &mut cache);
        let visible_rgba = sample_px(&out);
        let visible_surface = cache.frame[index].swatch;
        assert_eq!(visible_surface.height, 50);
        render_map(&RenderInput { server: &server_fine, ..visible_only }, &mut out, &mut cache);
        let server_rgba = sample_px(&out);
        assert_eq!(cache.frame[index].swatch.height, 55);
        render_map(&RenderInput { server: &server_coarse, ..visible_only }, &mut out, &mut cache);
        // The coarser tile can cast a shadow but cannot replace the finer surface.
        assert_eq!(cache.frame[index].swatch.height, visible_surface.height);
        assert_eq!(cache.frame[index].swatch.rgb, visible_surface.rgb);
        let mut dark = vec![0; (W * H * 4) as usize];
        let dark_stats = render_map(&RenderInput { sky_light: 3, ..visible_only }, &mut dark, &mut cache);
        assert_eq!(dark_stats.seed_calls, 0);
        assert!(sample_px(&dark)[..3].iter().zip(&visible_rgba[..3]).all(|(d, b)| d < b));
        if zoom != 3.5 { assert!(dark[..3].iter().zip(&out[..3]).any(|(d, b)| d < b)); }
        assert_ne!(chunk_rgba, current_rgba);
        assert_ne!(current_rgba, server_rgba);
        assert_ne!(server_rgba, visible_rgba);
    }

    let atlas: Vec<_> = (0..256 * 256 * 4).map(|i| (i / 4) as u8).collect();
    let input = RenderInput { geo: &geo, flat: false, seed_available: false, sky_light: 15, tiles: &tiles, chunks: &chunks, current: &empty, server: &empty, visible: &empty, pixels: &atlas, averages: &averages, center: Vec2::ZERO, zoom: 4. };
    let mut out = vec![0; (W * H * 4) as usize];
    render_map(&input, &mut out, &mut cache);
    let delta = IVec2::new(-1, 3);
    let moved = RenderInput { center: input.center + delta.as_vec2() / input.zoom, ..input };
    assert!(same_samples(&moved, input.center, delta));
    render_frame(&moved, &mut out, &mut cache, Some(delta));
    let mut fresh = vec![0; out.len()];
    render_map(&moved, &mut fresh, &mut cache);
    assert!(out == fresh);
    let old = Vec2::splat(512.);
    let shift = IVec2::new(2, 0);
    let rounded = RenderInput { center: old + shift.as_vec2() / 3.5, zoom: 3.5, ..input };
    assert!(!same_samples(&rounded, old, shift));
    let old = Vec2::new(-0.06250003, 0.);
    let rounded = RenderInput { center: old + shift.as_vec2() / 3.5, ..rounded };
    assert!(!same_samples(&rounded, old, shift));
}

#[cfg(test)]
#[test]
fn panning_a_column_out_of_view_removes_its_shadow() {
    let geo = sc_world::geography::Geography::new(7, Default::default());
    let ground = crate::Surface {
        sample: horizon::Sample { block_value: 3, height: 0, climate: 0, cover: horizon::Cover::None },
        light: Some(15),
    };
    let mut column = ground;
    column.sample.height = 300;
    let mut cells = Box::new([Some(ground); 256]);
    cells[0] = Some(column);
    let chunks = HashMap::from([(IVec2::ZERO, cells)]);
    let empty = HashMap::new();
    let input = RenderInput {
        geo: &geo, flat: false, seed_available: false, sky_light: 15, tiles: &[0; 1024],
        chunks: &chunks, current: &empty, server: &empty, visible: &empty,
        pixels: &[], averages: &[Vec3::splat(0.5); 256],
        center: Vec2::new(W as f32, H as f32) / 2., zoom: 1.,
    };
    let mut cache = SeedCache::default();
    let mut pixels = vec![0; (W * H * 4) as usize];
    render_map(&input, &mut pixels, &mut cache);
    let original = pixels.clone();
    let moved = RenderInput { center: input.center + Vec2::X, ..input };
    render_frame(&moved, &mut pixels, &mut cache, Some(IVec2::X));
    let red = |x: usize| (5 * W as usize + x) * 4;
    assert!(pixels[red(9)] > original[red(10)]);
    let mut fresh = vec![0; pixels.len()];
    render_map(&moved, &mut fresh, &mut SeedCache::default());
    assert!(pixels == fresh);
    render_frame(&input, &mut pixels, &mut cache, Some(IVec2::NEG_X));
    assert!(pixels == original);
}
