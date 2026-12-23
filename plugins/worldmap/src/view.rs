use bevy::{asset::RenderAssetUsages, image::ImageSampler, input::{mouse::MouseWheel, touch::Touches}, prelude::*, render::render_resource::{Extent3d, TextureDimension, TextureFormat}};
use sc_client::{client::Client, Session};
use sc_render::world_texture::WorldAtlas;
use sc_world::{horizon, terrain::{self, Terrain}};
use crate::SurfaceCache;

const W: u32 = 512;
const H: u32 = 320;

#[derive(Resource)]
struct MapView {
    center: Vec2,
    zoom: f32,
    image: Handle<Image>,
    dirty: bool,
    last_drawn: Option<(Vec2, f32, bool, bool)>,
    visits_stamp: u64,
    world: Option<[u8; 16]>,
    drag: Option<Vec2>,
    pinch: Option<f32>,
    avatar_skin: String,
    seed_cache: SeedCache,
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
    commands.insert_resource(MapView { center: Vec2::ZERO, zoom: 2., image: handle.clone(), dirty: true, last_drawn: None, visits_stamp: 0, world: None, drag: None, pinch: None, avatar_skin: String::new(), seed_cache: SeedCache::default(), geography: None });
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
    let point = (position - view.center) * view.zoom * size / Vec2::new(W as f32, H as f32) + size / 2.;
    node.display = if open && point.x >= 12. && point.y >= 12. && point.x < size.x - 12. && point.y < size.y - 12. { Display::Flex } else { Display::None };
    node.left = Val::Px(point.x - 12.); node.top = Val::Px(point.y - 12.);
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

fn update(mut game: ResMut<Session>, client: Res<Client>, mut view: ResMut<MapView>, cache: Res<SurfaceCache>, panels: Query<&sc_ui_hud::ui::panel_motion::Motion, With<Panel>>) {
    if game.map_open && (!game.playing || !sc_ui_hud::survival_hud::available(&game)) { game.map_open = false; }
    let open = game.map_open;
    if !game.started || view.world != Some(client.world_id) {
        if view.world.is_some() { view.seed_cache.clear(); }
        view.world = None;
    }
    let pos = client.avatar.map(|a| Vec2::new(a.eye.x, a.eye.z)).unwrap_or_default();
    if open && (!panels.single().is_ok_and(|panel| panel.open) || view.world != Some(client.world_id)) {
        view.center = pos; view.world = Some(client.world_id); view.dirty = true; view.last_drawn = None;
    }
    if open && cache.is_changed() { view.dirty = true; }
}

type AvatarNodes<'w, 's> = Query<'w, 's, (&'static mut Node, &'static mut ImageNode), (With<Avatar>, Without<Panel>)>;
fn update_ui(game: Res<Session>, client: Res<Client>, assets: Res<AssetServer>, mut view: ResMut<MapView>, mut panels: Query<&mut sc_ui_hud::ui::panel_motion::Motion, With<Panel>>, mut avatars: AvatarNodes, image: Query<&ComputedNode, With<MapImage>>) {
    let open = game.map_open;
    let pos = client.avatar.map(|a| Vec2::new(a.eye.x, a.eye.z)).unwrap_or_default();
    for mut motion in &mut panels { motion.open = open; }
    if let Ok(size) = image.single() {
        let size = size.size() * size.inverse_scale_factor();
        for (mut node, mut image) in &mut avatars {
            position_avatar(&mut node, pos, size, &view, game.map_open);
            if view.avatar_skin != game.player_skin || image.image == Handle::default() {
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
    let old_center = view.center;
    let old_zoom = view.zoom;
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
    if view.center != old_center || view.zoom != old_zoom { view.dirty = true; }
}

fn visits_stamp(visits: [&sc_client::visits::Tiles; 2]) -> u64 {
    use std::hash::{Hash, Hasher};
    visits.into_iter().enumerate().fold(0, |stamp, (source, tiles)| {
        tiles.iter().fold(stamp, |stamp, (key, tile)| {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            (source, key, tile.revision).hash(&mut hash);
            stamp ^ hash.finish()
        })
    })
}

fn visited_surface(cell: IVec2, visits: [&sc_client::visits::Tiles; 2], levels: &[Vec<u16>]) -> Option<horizon::Sample> {
    visits.iter().zip(levels).find_map(|(tiles, levels)| levels.iter().find_map(|&step| {
        let key = horizon::TileKey::at(cell, step);
        let tile = tiles.get(&key)?;
        let local = (cell - key.origin()).div_euclid(IVec2::splat(i32::from(step)));
        tile.samples.top((local.x + 16 * local.y) as usize)
    }))
}

fn draw(game: Res<Session>, mut view: ResMut<MapView>, client: Res<Client>, terrain: Res<Terrain>, cache: Res<SurfaceCache>, atlas: Option<Res<WorldAtlas>>, mut images: ResMut<Assets<Image>>) {
    let Some(atlas) = atlas else { return; };
    if !game.map_open { return; }
    let visits = [&client.visits.current, &client.visits.visible];
    let stamp = visits_stamp(visits);
    let visits_changed = stamp != view.visits_stamp;
    if !view.dirty && !visits_changed && !atlas.is_changed() && !cache.is_changed() && view.last_drawn.is_some_and(|(_, _, seed, flat)| seed == client.seed_terrain_available && flat == terrain.flat) { return; }
    let continent = terrain.continent();
    if view.geography.as_ref().is_none_or(|(seed, settings, _)| *seed != terrain.seed || *settings != continent) {
        view.seed_cache.clear();
        view.last_drawn = None;
        view.geography = Some((terrain.seed, continent, sc_core::noise::Geography::new(terrain.seed, continent)));
    }
    let shift = view.last_drawn.filter(|(_, zoom, seed, flat)| *zoom == view.zoom && *seed == client.seed_terrain_available && *flat == terrain.flat && !cache.is_changed() && !atlas.is_changed() && !visits_changed).map(|(center, _, _, _)| ((view.center - center) * view.zoom).round().as_ivec2());
    if shift == Some(IVec2::ZERO) { view.dirty = false; return; }
    let shift = shift.filter(|s| s.x.unsigned_abs() < W && s.y.unsigned_abs() < H);
    let center = match (shift, view.last_drawn) { (Some(s), Some((center, _, _, _))) => center + s.as_vec2() / view.zoom, _ => view.center };
    let Some(mut image) = images.get_mut(&view.image) else { return; };
    let Some(data) = image.data.as_mut() else { return; };
    let view = &mut *view;
    let Some((_, _, geo)) = view.geography.as_ref() else { return; };
    let profile = std::env::var_os("SC_WORLDMAP_PROFILE").map(|_| bevy::platform::time::Instant::now());
    let stats = render_region(RenderInput { geo, flat: terrain.flat, seed_available: client.seed_terrain_available, tiles: &terrain.tiles, chunks: &cache.chunks, visits, pixels: &atlas.source_pixels, averages: atlas.averages(), center, zoom: view.zoom }, data, &mut view.seed_cache, shift);
    view.last_drawn = Some((center, view.zoom, client.seed_terrain_available, terrain.flat));
    view.visits_stamp = stamp;
    if let Some(start) = profile { eprintln!("worldmap draw: zoom={:.3} ms={:.2} confirmed={} seed_calls={} pixels={}", view.zoom, start.elapsed().as_secs_f64() * 1000., stats.confirmed_pixels, stats.seed_calls, stats.pixels); }
    view.dirty = false;
}


pub struct RenderInput<'a> {
    pub geo: &'a sc_core::noise::Geography,
    pub flat: bool,
    pub seed_available: bool,
    pub tiles: &'a [u8; 1024],
    pub chunks: &'a std::collections::HashMap<IVec2, Box<[Option<crate::Surface>; 256]>>,
    pub visits: [&'a sc_client::visits::Tiles; 2],
    pub pixels: &'a [u8],
    pub averages: &'a [Vec3],
    pub center: Vec2,
    pub zoom: f32,
}

#[derive(Default)]
pub struct RenderStats { pub confirmed_pixels: usize, pub seed_calls: usize, pub pixels: usize }

#[derive(Default)]
pub struct SeedCache {
    samples: std::collections::HashMap<IVec2, horizon::Sample>,
}
impl SeedCache {
    pub fn clear(&mut self) { self.samples.clear(); }
}

pub fn render_map(input: RenderInput<'_>, data: &mut [u8], seed_cache: &mut SeedCache) -> RenderStats {
    render_region(input, data, seed_cache, None)
}

fn render_region(input: RenderInput<'_>, data: &mut [u8], seed_cache: &mut SeedCache, shift: Option<IVec2>) -> RenderStats {
    let (left, top, right, bottom) = if let Some(shift) = shift {
        let left = (-shift.x).max(0) as u32;
        let top = (-shift.y).max(0) as u32;
        let right = (W as i32 - shift.x.max(0)) as u32;
        let bottom = (H as i32 - shift.y.max(0)) as u32;
        for row in 0..bottom - top {
            let y = if shift.y >= 0 { top + row } else { bottom - 1 - row };
            let src = (((y as i32 + shift.y) as u32 * W + (left as i32 + shift.x) as u32) * 4) as usize;
            let dst = ((y * W + left) * 4) as usize;
            data.copy_within(src..src + ((right - left) * 4) as usize, dst);
        }
        (left, top, right, bottom)
    } else { (0, 0, 0, 0) };
    let mut pixels = 0;
    let geo = input.geo;
    if seed_cache.samples.len() >= 262_144 { seed_cache.clear(); }
    let grid = (1. / input.zoom).ceil().max(1.) as i32;
    let levels: Vec<Vec<u16>> = input.visits.iter().map(|tiles| {
        let mut levels: Vec<_> = tiles.keys().map(|key| key.step).collect();
        levels.sort_unstable(); levels.dedup(); levels
    }).collect();
    let width = (input.pixels.len() / 4).isqrt();
    let mut confirmed = 0usize;
    let mut seed_calls = 0usize;
    let mut columns = std::collections::HashMap::new();
    for y in 0..H {
        let (a, b) = if y >= top && y < bottom { (left, right) } else { (W, W) };
        for x in (0..a).chain(b..W) {
        pixels += 1;
        let p = input.center + (Vec2::new(x as f32, y as f32) - Vec2::new(W as f32, H as f32) / 2.) / input.zoom;
        let cell = p.floor().as_ivec2();
        let mut sample_cell = || {
            let key = cell.div_euclid(IVec2::splat(16));
            let local = cell.rem_euclid(IVec2::splat(16));
            let known = input.chunks.get(&key).and_then(|c| c[(local.x + 16 * local.y) as usize]);
            let known = known.or_else(|| visited_surface(cell, input.visits, &levels).map(|sample| crate::Surface { sample, light: None }));
            let sample = known.map(|v| v.sample).or_else(|| {
                if !input.seed_available { return None; }
                let key = cell.div_euclid(IVec2::splat(grid)) * grid;
                if let Some(sample) = seed_cache.samples.get(&key) { return Some(*sample); }
                seed_calls += 1;
                let sample = horizon::sample(geo, input.flat, key);
                seed_cache.samples.insert(key, sample);
                Some(sample)
            })?;
            let id = (sample.top_value() & 1023) as u16;
            let slot = sc_render::render::face_slot(input.tiles, sample.top_value(), 4) as usize;
            let (t, h) = terrain::unpack_climate(sample.climate);
            let tint = terrain::tint_srgb(id, t, h, sample.height as i32, true);
            let light = known.and_then(|s| s.light).map_or(1., |n| (n as f32 / 15.).clamp(0.15, 1.));
            let brightness = if known.is_some() { 1. } else { 0.62 } * light;
            let average = input.averages.get(slot).map_or([0; 3], |color| [(color.x * 255.) as u8, (color.y * 255.) as u8, (color.z * 255.) as u8]);
            Some((slot, tint, brightness, average, known.is_some()))
        };
        let column = if input.zoom > 1. { *columns.entry(cell).or_insert_with(&mut sample_cell) } else { sample_cell() };
        let mut rgb = [35u8, 35, 31];
        if let Some((slot, tint, brightness, mut base, known)) = column {
            confirmed += usize::from(known);
            if input.zoom >= 2. && width >= 16 {
                let tile = width / 16;
                let uv = p - p.floor();
                let tx = slot % 16 * tile + ((uv.x * tile as f32) as usize).min(tile - 1);
                let ty = slot / 16 * tile + ((uv.y * tile as f32) as usize).min(tile - 1);
                if let Some(pixel) = input.pixels.get((ty * width + tx) * 4..(ty * width + tx) * 4 + 3) { base.copy_from_slice(pixel); }
            }
            for c in 0..3 { rgb[c] = (base[c] as f32 * tint[c] as f32 / 255. * brightness).clamp(0., 255.) as u8; }
        }
        let offset = ((y * W + x) * 4) as usize; data[offset..offset + 3].copy_from_slice(&rgb); data[offset + 3] = 255;
    }}
    RenderStats { confirmed_pixels: confirmed, seed_calls, pixels }
}

#[cfg(test)]
#[test]
fn visited_surface_uses_current_and_negative_coordinates() {
    use std::sync::Arc;
    let mut chunk = sc_world::terrain::Chunk::empty();
    chunk.set(15, 50, 15, 3);
    let key = horizon::TileKey::at(IVec2::splat(-1), 1);
    let tile = Arc::new(horizon::Tile { key, revision: 1, samples: horizon::Samples::from_chunk(&chunk) });
    let mut current = sc_client::visits::Tiles::new();
    let mut visible = sc_client::visits::Tiles::new();
    visible.insert(key, tile);
    chunk.set(15, 60, 15, 3);
    current.insert(key, Arc::new(horizon::Tile { key, revision: 2, samples: horizon::Samples::from_chunk(&chunk) }));
    let levels = vec![vec![1], vec![1]];
    assert_eq!(visited_surface(IVec2::splat(-1), [&current, &visible], &levels).map(|s| s.height), Some(60));
    current.clear();
    assert_eq!(visited_surface(IVec2::splat(-1), [&current, &visible], &levels).map(|s| s.height), Some(50));
}
