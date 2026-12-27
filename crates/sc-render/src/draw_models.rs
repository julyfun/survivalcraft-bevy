//! Block draw queued vertices, UVs, colors, textures and presentation metadata.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    io::{self, Read},
    sync::{Arc, Mutex, OnceLock},
};
#[path = "pumpkin_draw_parity.rs"]
mod pumpkin_parity;
pub use pumpkin_parity::verify as verify_pumpkins;
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}
pub struct Geometry {
    pub texture: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
const MAX_CACHE_BYTES: usize = 2 * 1024 * 1024;

struct GeometryMeta {
    texture: String,
    data_offset: u64,
    vertex_count: u32,
    index_count: u32,
}

#[derive(Default)]
struct GeometryCache {
    entries: HashMap<usize, (Arc<Geometry>, usize)>,
    order: VecDeque<usize>,
    bytes: usize,
}

impl GeometryCache {
    fn touch(&mut self, index: usize) {
        if self.order.back() != Some(&index) {
            if let Some(pos) = self.order.iter().position(|&id| id == index) {
                self.order.remove(pos);
            }
            self.order.push_back(index);
        }
    }

    fn get(&mut self, index: usize) -> Option<Arc<Geometry>> {
        let geometry = Arc::clone(&self.entries.get(&index)?.0);
        self.touch(index);
        Some(geometry)
    }

    fn insert(&mut self, index: usize, geometry: Arc<Geometry>) -> Arc<Geometry> {
        if let Some((existing, _)) = self.entries.get(&index) {
            let existing = Arc::clone(existing);
            self.touch(index);
            return existing;
        }
        let size = geometry.vertices.len() * std::mem::size_of::<Vertex>()
            + geometry.indices.len() * std::mem::size_of::<u32>()
            + geometry.texture.len();
        while self.bytes + size > MAX_CACHE_BYTES
            && let Some(evicted) = self.order.pop_front()
        {
            if let Some((_, evicted_size)) = self.entries.remove(&evicted) {
                self.bytes = self.bytes.saturating_sub(evicted_size);
            }
        }
        self.order.push_back(index);
        self.bytes += size;
        self.entries.insert(index, (Arc::clone(&geometry), size));
        geometry
    }
}

struct GeometryStore {
    source: &'static [u8],
    gzipped: bool,
    meta: Vec<GeometryMeta>,
    preloaded: Vec<Arc<Geometry>>,
    cache: Mutex<GeometryCache>,
}

impl GeometryStore {
    fn fallback(&self, index: usize, error: &io::Error) -> Arc<Geometry> {
        error!("Cannot decode block draw geometry #{index}: {error}");
        Arc::new(Geometry {
            texture: self
                .meta
                .get(index)
                .map_or_else(String::new, |m| m.texture.clone()),
            vertices: Vec::new(),
            indices: Vec::new(),
        })
    }

    fn get(&self, index: usize) -> Arc<Geometry> {
        if let Some(geometry) = self.preloaded.get(index) {
            return Arc::clone(geometry);
        }
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(geometry) = cache.get(index) {
            return geometry;
        }
        drop(cache);
        let decoded = self
            .decode_one(index)
            .map(Arc::new)
            .unwrap_or_else(|error| self.fallback(index, &error));
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.insert(index, decoded)
    }

    fn decode_slots(&self, slots: &[usize]) -> HashMap<usize, Arc<Geometry>> {
        let mut out = HashMap::with_capacity(slots.len());
        if slots.is_empty() {
            return out;
        }
        let mut sorted: Vec<usize> = Vec::with_capacity(slots.len());
        for &index in slots {
            if let Some(geom) = self.preloaded.get(index) {
                out.insert(index, Arc::clone(geom));
            } else {
                sorted.push(index);
            }
        }
        if sorted.is_empty() {
            return out;
        }
        sorted.sort_unstable_by_key(|&i| self.meta.get(i).map_or(u64::MAX, |m| m.data_offset));
        sorted.dedup();
        if !self.gzipped {
            for index in sorted {
                let geom = self
                    .decode_one(index)
                    .map(Arc::new)
                    .unwrap_or_else(|error| self.fallback(index, &error));
                out.insert(index, geom);
            }
            return out;
        }
        let mut decoder = flate2::read::GzDecoder::new(self.source);
        let mut pos = 0u64;
        for index in sorted {
            let Some(meta) = self.meta.get(index) else {
                out.insert(
                    index,
                    self.fallback(index, &invalid(format!("Invalid geometry slot {index}"))),
                );
                continue;
            };
            let skip = meta.data_offset.saturating_sub(pos);
            if skip > 0 {
                if let Err(error) = io::copy(&mut decoder.by_ref().take(skip), &mut io::sink()) {
                    out.insert(index, self.fallback(index, &error));
                    break;
                }
                pos += skip;
            }
            let body_size = u64::from(meta.vertex_count) * 24 + u64::from(meta.index_count) * 4;
            match decode_geometry_body(&mut decoder, meta) {
                Ok(geometry) => {
                    pos += body_size;
                    out.insert(index, Arc::new(geometry));
                }
                Err(error) => {
                    out.insert(index, self.fallback(index, &error));
                    break;
                }
            }
        }
        out
    }

    fn decode_one(&self, index: usize) -> io::Result<Geometry> {
        let meta = self
            .meta
            .get(index)
            .ok_or_else(|| invalid(format!("Invalid geometry slot {index}")))?;
        if !self.gzipped {
            let start = meta.data_offset as usize;
            let mut slice = self
                .source
                .get(start..)
                .ok_or_else(|| invalid("Geometry offset out of bounds"))?;
            return decode_geometry_body(&mut slice, meta);
        }
        let mut decoder = flate2::read::GzDecoder::new(self.source);
        io::copy(&mut decoder.by_ref().take(meta.data_offset), &mut io::sink())?;
        decode_geometry_body(&mut decoder, meta)
    }

    fn decode_all(&self) -> io::Result<Vec<Geometry>> {
        if !self.gzipped {
            return (0..self.meta.len()).map(|i| self.decode_one(i)).collect();
        }
        let mut decoder = flate2::read::GzDecoder::new(self.source);
        let mut pos = 0u64;
        let mut out = Vec::with_capacity(self.meta.len());
        for meta in &self.meta {
            let skip = meta.data_offset.saturating_sub(pos);
            if skip > 0 {
                io::copy(&mut decoder.by_ref().take(skip), &mut io::sink())?;
                pos += skip;
            }
            let body_size = u64::from(meta.vertex_count) * 24 + u64::from(meta.index_count) * 4;
            out.push(decode_geometry_body(&mut decoder, meta)?);
            pos += body_size;
        }
        Ok(out)
    }
}

pub struct Model {
    pub value: u32,
    store: Arc<GeometryStore>,
    geometry: [usize; 6],
    pub billboard: bool,
    pub icon_view: [f32; 3],
    pub icon_offset: [f32; 3],
    pub icon_scale: f32,
    pub first_person_scale: f32,
    pub first_person_rotation: [f32; 3],
    pub first_person_offset: [f32; 3],
}
#[derive(Clone, Copy)]
pub enum Mode {
    Ui = 0,
    First = 1,
    Third = 2,
    World = 3,
}
pub struct Data {
    store: Arc<GeometryStore>,
    pub models: Vec<Model>,
    lookup: BTreeMap<u32, usize>,
}
fn bytes<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut value = [0; N];
    input.read_exact(&mut value)?;
    Ok(value)
}

fn word(input: &mut impl Read) -> io::Result<u32> {
    Ok(u32::from_le_bytes(bytes(input)?))
}

fn float(input: &mut impl Read) -> io::Result<f32> {
    Ok(f32::from_bits(word(input)?))
}

fn vector(input: &mut impl Read) -> io::Result<[f32; 3]> {
    Ok([float(input)?, float(input)?, float(input)?])
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

const BOAT_TEXTURE: &str = "Textures/Boat.png";

// Some model faces, including the end of the switch lever, use a repeated
// atlas tile. Resolve the repeat before sampling with the clamped block atlas.
pub(crate) fn atlas_model_uv(uv: [f32; 2]) -> [f32; 2] {
    uv.map(|p| {
        if (0.0..=1.0).contains(&p) {
            p
        } else {
            p.rem_euclid(1.)
        }
    })
}

fn decode_geometry_body(input: &mut impl Read, meta: &GeometryMeta) -> io::Result<Geometry> {
    let mut vertices = Vec::with_capacity(meta.vertex_count as usize);
    for _ in 0..meta.vertex_count {
        let vertex = Vertex {
            position: vector(input)?,
            uv: [float(input)?, float(input)?],
            color: bytes(input)?,
        };
        if vertex
            .position
            .iter()
            .chain(&vertex.uv)
            .any(|value| !value.is_finite())
        {
            return Err(invalid(format!("Invalid vertex for {}", meta.texture)));
        }
        vertices.push(vertex);
    }
    if meta.texture == BOAT_TEXTURE {
        // Expand BoatItem's atlas tile (4, 0) to the standalone texture.
        for vertex in &mut vertices {
            vertex.uv = [vertex.uv[0] * 16. - 4., vertex.uv[1] * 16.];
        }
    }
    let mut indices = Vec::with_capacity(meta.index_count as usize);
    for _ in 0..meta.index_count {
        let index = word(input)?;
        if index >= meta.vertex_count {
            return Err(invalid(format!("Invalid vertex index for {}", meta.texture)));
        }
        indices.push(index);
    }
    Ok(Geometry {
        texture: meta.texture.clone(),
        vertices,
        indices,
    })
}

fn catalog(
    cache: &'static OnceLock<Result<Data, String>>,
    name: &str,
    read: impl FnOnce() -> io::Result<Data>,
) -> Result<&'static Data, &'static String> {
    cache
        .get_or_init(|| {
            read().map_err(|error| {
                let message = format!("Cannot load {name} model catalog: {error}");
                error!("{message}");
                message
            })
        })
        .as_ref()
}

pub fn data() -> Result<&'static Data, &'static String> {
    static CACHE: OnceLock<Result<Data, String>> = OnceLock::new();
    catalog(&CACHE, "block draw", || {
        scan_index(include_bytes!("../../../data/draw-models24.bin.gz"), true)
    })
}

fn weapon_data() -> Result<&'static Data, &'static String> {
    static CACHE: OnceLock<Result<Data, String>> = OnceLock::new();
    catalog(&CACHE, "weapon", || {
        scan_index(include_bytes!("../../../data/weapon-draw24.bin.gz"), true)
    })
}

fn pumpkin_data() -> Result<&'static Data, &'static String> {
    static CACHE: OnceLock<Result<Data, String>> = OnceLock::new();
    catalog(&CACHE, "pumpkin", || {
        scan_index(include_bytes!("../../../data/pumpkin-draw24.bin"), false)
    })
}

fn editor_data() -> Result<&'static Data, &'static String> {
    static CACHE: OnceLock<Result<Data, String>> = OnceLock::new();
    catalog(&CACHE, "weapon editor", || {
        scan_index(
            include_bytes!("../../../data/weapon-editor-draw24.bin.gz"),
            true,
        )
    })
}

pub struct PluginModelSpec {
    pub value: u32,
    pub geometry: [usize; 6],
    pub billboard: bool,
    pub icon_view: [f32; 3],
    pub icon_offset: [f32; 3],
    pub icon_scale: f32,
    pub first_person_scale: f32,
    pub first_person_rotation: [f32; 3],
    pub first_person_offset: [f32; 3],
}

pub struct PluginModels {
    pub canonical: fn(u32) -> Option<u32>,
    pub items: Data,
    pub editors: Data,
}

impl PluginModels {
    pub fn from_geometries(
        canonical: fn(u32) -> Option<u32>,
        geometries: Vec<Geometry>,
        items: Vec<PluginModelSpec>,
        editors: Vec<PluginModelSpec>,
    ) -> Self {
        let meta = geometries
            .iter()
            .map(|g| GeometryMeta {
                texture: g.texture.clone(),
                data_offset: 0,
                vertex_count: g.vertices.len() as u32,
                index_count: g.indices.len() as u32,
            })
            .collect();
        let store = Arc::new(GeometryStore {
            source: &[],
            gzipped: false,
            meta,
            preloaded: geometries.into_iter().map(Arc::new).collect(),
            cache: Mutex::new(GeometryCache::default()),
        });
        let build = |specs: Vec<PluginModelSpec>| {
            let mut lookup = BTreeMap::new();
            let mut models = Vec::with_capacity(specs.len());
            for spec in specs {
                lookup.insert(spec.value, models.len());
                models.push(Model {
                    value: spec.value,
                    store: Arc::clone(&store),
                    geometry: spec.geometry,
                    billboard: spec.billboard,
                    icon_view: spec.icon_view,
                    icon_offset: spec.icon_offset,
                    icon_scale: spec.icon_scale,
                    first_person_scale: spec.first_person_scale,
                    first_person_rotation: spec.first_person_rotation,
                    first_person_offset: spec.first_person_offset,
                });
            }
            Data {
                store: Arc::clone(&store),
                models,
                lookup,
            }
        };
        Self {
            canonical,
            items: build(items),
            editors: build(editors),
        }
    }
}

static PLUGIN_FACTORY: OnceLock<fn() -> Option<PluginModels>> = OnceLock::new();

pub fn register_plugin_models(factory: fn() -> Option<PluginModels>) {
    let _ = PLUGIN_FACTORY.set(factory);
}

fn plugin_data() -> Option<&'static PluginModels> {
    static CACHE: OnceLock<Option<PluginModels>> = OnceLock::new();
    let factory = PLUGIN_FACTORY.get()?;
    CACHE.get_or_init(factory).as_ref()
}

pub fn editor_model(value: u32) -> Option<&'static Model> {
    let canonical = model(value)?;
    if let Some(plugin) = plugin_data()
        && let Some(&index) = plugin.editors.lookup.get(&canonical.value)
    {
        return plugin.editors.models.get(index);
    }
    let data = editor_data().ok()?;
    data.lookup
        .get(&canonical.value)
        .and_then(|&index| data.models.get(index))
}

fn scan_index(source: &'static [u8], gzipped: bool) -> io::Result<Data> {
    if gzipped {
        let mut decoder = flate2::read::GzDecoder::new(source);
        scan_stream(&mut decoder, source, true)
    } else {
        let mut cursor = source;
        scan_stream(&mut cursor, source, false)
    }
}

#[cfg(test)]
fn decode_bytes(mut input: &[u8]) -> io::Result<Data> {
    scan_stream(&mut input, &[], false)
}

fn scan_stream(input: &mut impl Read, source: &'static [u8], gzipped: bool) -> io::Result<Data> {
    if &bytes::<8>(input)? != b"DB24\x02\0\0\0" {
        return Err(invalid("Invalid block draw header"));
    }
    let geometry_count = word(input)?;
    let model_count = word(input)?;
    let mut offset = 16u64;
    let mut meta = Vec::with_capacity(geometry_count as usize);
    for _ in 0..geometry_count {
        let length = usize::from(u16::from_le_bytes(bytes(input)?));
        offset += 2;
        let mut name = vec![0u8; length];
        input.read_exact(&mut name)?;
        offset += length as u64;
        let texture = String::from_utf8(name)
            .map_err(|error| invalid(format!("Invalid texture name: {error}")))?;
        let vertex_count = word(input)?;
        let index_count = word(input)?;
        offset += 8;
        if !index_count.is_multiple_of(3) {
            return Err(invalid(format!("Invalid triangle count for {texture}")));
        }
        let body_size = u64::from(vertex_count) * 24 + u64::from(index_count) * 4;
        let data_offset = offset;
        let skipped = io::copy(&mut input.by_ref().take(body_size), &mut io::sink())?;
        if skipped != body_size {
            return Err(invalid(format!("Truncated geometry for {texture}")));
        }
        offset += body_size;
        meta.push(GeometryMeta {
            texture,
            data_offset,
            vertex_count,
            index_count,
        });
    }
    let mut models = Vec::with_capacity(model_count as usize);
    let mut lookup = BTreeMap::new();
    for _ in 0..model_count {
        let value = word(input)?;
        let mut geometry = [0; 6];
        for index in &mut geometry {
            let slot = word(input)? as usize;
            if slot >= meta.len() {
                return Err(invalid(format!("Invalid geometry index for item {value}")));
            }
            *index = slot;
        }
        let billboard = word(input)? != 0;
        if value == 178 {
            // BoatItem already includes the -0.4 Y offset in every draw pose.
            for slot in geometry {
                meta[slot].texture = BOAT_TEXTURE.into();
            }
        }
        let icon_view = vector(input)?;
        let icon_offset = vector(input)?;
        let icon_scale = float(input)?;
        let first_person_scale = float(input)?;
        let first_person_rotation = vector(input)?;
        let first_person_offset = vector(input)?;
        let model = move |store| Model {
            value,
            store,
            geometry,
            billboard,
            icon_view,
            icon_offset,
            icon_scale,
            first_person_scale,
            first_person_rotation,
            first_person_offset,
        };
        if lookup.insert(value, models.len()).is_some() {
            return Err(invalid(format!(
                "Duplicate block draw model for item {value}"
            )));
        }
        models.push(model);
    }
    let mut trailing = [0u8; 1];
    if input.read(&mut trailing)? != 0 {
        return Err(invalid("Invalid block draw model table length"));
    }
    let store = Arc::new(GeometryStore {
        source,
        gzipped,
        meta,
        preloaded: Vec::new(),
        cache: Mutex::new(GeometryCache::default()),
    });
    let models = models
        .into_iter()
        .map(|build| build(Arc::clone(&store)))
        .collect();
    Ok(Data {
        store,
        models,
        lookup,
    })
}
pub fn model(value: u32) -> Option<&'static Model> {
    let value = value & !0x3c00;
    if let Some(plugin) = plugin_data()
        && let Some(key) = (plugin.canonical)(value)
        && let Some(&index) = plugin.items.lookup.get(&key)
    {
        return plugin.items.models.get(index);
    }
    vanilla_model(value)
}

pub fn vanilla_model(value: u32) -> Option<&'static Model> {
    let d = data().ok()?;
    let value = value & !0x3c00;
    let mut clean = sc_world::item_damage::without_wear(value);
    // Only type and scale affect the mesh, even for non-edible eggs.
    if clean & 1023 == 118 {
        clean &= !((2 | 65536) << 14);
    }
    let original = d
        .lookup
        .get(&value)
        .or_else(|| d.lookup.get(&clean))
        .map(|&i| &d.models[i]);
    if original.is_some() {
        return original;
    }
    let contents = clean & 1023;
    let data = clean >> 14;
    // The drop transform clears the cut-face direction and preserves higher
    // data bits. Standalone logs use the bark and end grain for their species.
    if crate::render::wood_bark_tile(contents as u16).is_some() {
        return d.lookup.get(&contents).map(|&i| &d.models[i]);
    }
    if matches!(contents, 131 | 244) {
        // Block rendering reads size only. Even-size states already exist in the
        // canonical table with the dead flag; reuse those unchanged captures.
        let canonical = contents | (((data & 7) | 8) << 14);
        if let Some(&i) = d.lookup.get(&canonical) {
            return Some(&d.models[i]);
        }
        let extra = pumpkin_data().ok()?;
        return extra
            .lookup
            .get(&(contents | ((data & 7) << 14)))
            .map(|&i| &extra.models[i]);
    }
    let mask = match contents {
        186 | 188 | 216 => 0, // Program identifiers and dispenser settings do not affect icons.
        189 => 7,         // Gravestone variant without placement rotation.
        191 | 200 => 255, // Bow and crossbow draw and arrow bits.
        212 => 4,         // Musket hammer.
        _ => return None,
    };
    let key = contents | ((data & mask) << 14);
    if let Some(&index) = d.lookup.get(&key) {
        return Some(&d.models[index]);
    }
    let weapons = weapon_data().ok()?;
    weapons
        .lookup
        .get(&key)
        .map(|&index| &weapons.models[index])
}
pub fn projected_batch(models: &[&Model]) -> Vec<Arc<Geometry>> {
    let mut results: Vec<Option<Arc<Geometry>>> = vec![None; models.len()];
    let mut misses_by_store = HashMap::new();
    for (out_idx, model) in models.iter().enumerate() {
        let slot = model.geometry[5];
        let mut cache = model
            .store
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(geom) = cache.get(slot) {
            results[out_idx] = Some(geom);
        } else {
            let store_key = Arc::as_ptr(&model.store) as usize;
            misses_by_store
                .entry(store_key)
                .or_insert_with(|| (&model.store, Vec::new()))
                .1
                .push((out_idx, slot));
        }
    }
    for (_, (store, requests)) in misses_by_store {
        let slots: Vec<usize> = requests.iter().map(|&(_, slot)| slot).collect();
        let decoded = store.decode_slots(&slots);
        let mut cache = store
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (out_idx, slot) in requests {
            let geom = decoded.get(&slot).map_or_else(
                || {
                    store.fallback(
                        slot,
                        &invalid(format!("Missing decoded geometry slot {slot}")),
                    )
                },
                Arc::clone,
            );
            let cached = cache.insert(slot, geom);
            results[out_idx] = Some(cached);
        }
    }
    results
        .into_iter()
        .enumerate()
        .map(|(i, geom)| geom.unwrap_or_else(|| models[i].projected()))
        .collect()
}

impl Model {
    pub fn projected(&self) -> Arc<Geometry> {
        self.store.get(self.geometry[5])
    }

    pub fn projected_texture(&self) -> &str {
        &self.store.meta[self.geometry[5]].texture
    }

    pub fn geometry(&self, mode: Mode) -> Arc<Geometry> {
        self.store.get(self.geometry[mode as usize])
    }

    pub fn texture(&self, mode: Mode) -> &str {
        &self.store.meta[self.geometry[mode as usize]].texture
    }

    pub fn icon_rotation(&self) -> Quat {
        Transform::from_translation(Vec3::from_array(self.icon_view))
            .looking_at(Vec3::ZERO, Vec3::Y)
            .rotation
            .conjugate()
    }
}
impl Geometry {
    pub fn world_mesh(&self, value: u32, tint: [f32; 4]) -> Mesh {
        let mut mesh = self.mesh();
        let id = (value & 1023) as u16;
        let original = sc_world::terrain::tint_color(id, 8, 15, 64, true);
        if original != [1.; 4]
            && let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            for (i, c) in colors.iter_mut().enumerate() {
                // Original Grass draws only its top with the climate color; other faces stay white.
                if id != 8 || (12..16).contains(&i) {
                    for channel in 0..3 {
                        c[channel] *= tint[channel] / original[channel].max(0.00001);
                    }
                }
            }
        }
        mesh
    }
    pub(crate) fn sample_uv(&self, vertex: &Vertex) -> [f32; 2] {
        if self.texture == "Textures/Blocks.png" {
            atlas_model_uv(vertex.uv)
        } else {
            vertex.uv
        }
    }

    pub fn mesh(&self) -> Mesh {
        let positions: Vec<_> = self.vertices.iter().map(|v| v.position).collect();
        let uv: Vec<_> = self.vertices.iter().map(|v| self.sample_uv(v)).collect();
        let colors: Vec<_> = self
            .vertices
            .iter()
            .map(|v| {
                Color::srgba_u8(v.color[0], v.color[1], v.color[2], v.color[3])
                    .to_linear()
                    .to_f32_array()
            })
            .collect();
        // Original primitives use clockwise front faces; Bevy uses counter-clockwise.
        let indices: Vec<_> = self
            .indices
            .chunks_exact(3)
            .flat_map(|t| [t[0], t[2], t[1]])
            .collect();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_smooth_normals()
    }
}
pub fn mesh(value: u32, mode: Mode) -> Option<Mesh> {
    if crate::leaves::supported(value) {
        let climate = sc_world::terrain::tint_color((value & 1023) as u16, 8, 15, 64, true);
        return crate::leaves::mesh(value, mode, crate::leaves::color(value, climate, None));
    }
    model(value).map(|m| m.geometry(mode).mesh())
}

pub fn verify() -> Result<serde_json::Value, String> {
    let d = data().map_err(String::clone)?;
    let geometries = d.store.decode_all().map_err(|error| error.to_string())?;
    let mut max_projection_error = 0f32;
    let mut max_billboard_error = 0f32;
    let mut source_vertices = 0;
    let mut billboard_values = 0;
    for m in &d.models {
        if !m.first_person_scale.is_finite()
            || m.first_person_rotation
                .iter()
                .chain(m.first_person_offset.iter())
                .any(|v| !v.is_finite())
        {
            return Err(format!("Invalid original pose {}", m.value));
        }
        for mode in [Mode::Ui, Mode::First, Mode::Third, Mode::World] {
            let g = &geometries[m.geometry[mode as usize]];
            source_vertices += g.vertices.len();
            if !g.indices.len().is_multiple_of(3)
                || g.indices.iter().any(|&i| i as usize >= g.vertices.len())
                || g.vertices
                    .iter()
                    .any(|v| v.position.iter().chain(v.uv.iter()).any(|f| !f.is_finite()))
            {
                return Err(format!("Invalid original mesh {}", m.value));
            }
        }
        let ui = &geometries[m.geometry[Mode::Ui as usize]];
        let expected = &geometries[m.geometry[5]];
        if ui.vertices.len() != expected.vertices.len() {
            return Err(format!("Projected vertex count {}", m.value));
        }
        let r = m.icon_rotation();
        for (a, b) in ui.vertices.iter().zip(&expected.vertices) {
            let p =
                r * (Vec3::from_array(a.position) * m.icon_scale + Vec3::from_array(m.icon_offset));
            max_projection_error = max_projection_error
                .max((p.x / 0.9 - b.position[0]).abs())
                .max((p.y / 0.9 - b.position[1]).abs());
        }
        if m.billboard {
            billboard_values += 1;
            let world = &geometries[m.geometry[Mode::World as usize]];
            let turned = &geometries[m.geometry[4]];
            if world.vertices.len() != turned.vertices.len() {
                return Err(format!("Billboard vertex count {}", m.value));
            }
            let right = Vec3::Z;
            let up = Vec3::Y;
            let r = Mat3::from_cols(right, up, right.cross(up));
            for (a, b) in world.vertices.iter().zip(&turned.vertices) {
                max_billboard_error = max_billboard_error.max(
                    (r * Vec3::from_array(a.position) - Vec3::from_array(b.position))
                        .abs()
                        .max_element(),
                );
            }
        }
    }
    if max_billboard_error > 0.00001 {
        return Err(format!(
            "Original projection error {max_projection_error}, billboard error {max_billboard_error}"
        ));
    }
    Ok(
        serde_json::json!({"values":d.models.len(),"unique_geometries":geometries.len(),"mode_vertices":source_vertices,"billboard_values":billboard_values,"unit_mesh_icon_reconstruction_max_error":max_projection_error,"uses_reference_projected_meshes":true,"max_reference_billboard_error":max_billboard_error}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn gravestone_item_models_preserve_variant_and_ignore_rotation() {
        for data in 0..16 {
            let value = 189 | (data << 14);
            assert_eq!(super::model(value).unwrap().value, 189 | ((data & 7) << 14));
        }
    }

    #[test]
    fn packed_log_values_use_their_species_drawblock_capture() {
        for id in [9, 10, 11, 255, 262] {
            for data in [0, 1, 2, 3, 4, 5, 0x3ffff] {
                let value = id | (data << 14) | (15 << 10);
                assert_eq!(super::model(value).map(|m| m.value), Some(id));
            }
        }
    }

    #[test]
    fn invalid_drawblock_catalog_lengths_are_reported() {
        let mut invalid = b"DB24\x02\0\0\0".to_vec();
        assert!(super::decode_bytes(&invalid).is_err());

        invalid.extend_from_slice(&1u32.to_le_bytes());
        invalid.extend_from_slice(&0u32.to_le_bytes());
        invalid.extend_from_slice(&u16::MAX.to_le_bytes());
        assert!(super::decode_bytes(&invalid).is_err());
    }
    #[test]
    fn original_drawblock_modes_and_icon_projection() {
        let report = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/draw24-reference-report.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}

#[cfg(test)]
mod egg_alias_tests {
    #[test]
    fn original_egg_type_mesh_aliases_for_laid_and_rot_states() {
        let data: serde_json::Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
            "furnace24/egg-aliases.json"
        ))
        .unwrap();
        for alias in data["aliases"].as_array().unwrap() {
            let value = alias["value"].as_u64().unwrap() as u32;
            let canonical = alias["canonical"].as_u64().unwrap() as u32;
            assert_eq!(
                super::model(value).map(|m| m.value),
                Some(canonical),
                "value {value}"
            );
        }
    }
}

#[cfg(test)]
#[path = "weapon_draw_tests.rs"]
mod weapon_tests;
