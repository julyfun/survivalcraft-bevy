//! Original block ancestry and fragment factory properties, shared by authority/presentation.
use crate::{
    block_debris::Spec,
    terrain::Terrain,
};
use bevy::{
    color::{Color, ColorToComponents},
    math::Vec3,
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Deserialize)]
pub struct Profile {
    pub id: u16,
    pub factory: String,
    pub leaf: bool,
    pub scale: f32,
    pub slots: Vec<i32>,
    pub slot_default: Option<i32>,
    pub slot_exceptions: Vec<[i32; 2]>,
    pub default_slot: i32,
    pub colored_slot: Option<i32>,
    pub colors: Option<Vec<i32>>,
    pub wild: Option<Vec<bool>>,
    pub sizes: Option<Vec<u8>>,
    pub materials: Option<Vec<usize>>,
    pub material_slots: Option<Vec<i32>>,
    pub deciduous: Option<Deciduous>,
}
#[derive(Deserialize)]
pub struct Deciduous {
    map: String,
    spring: [u8; 4],
    autumn1: [u8; 4],
    autumn2: [u8; 4],
    speed: f32,
    lightening: f32,
}
#[derive(Deserialize)]
struct Data {
    blocks: Vec<Profile>,
    #[serde(skip)]
    by_id: Vec<Option<usize>>,
    maps: BTreeMap<String, Vec<[u8; 4]>>,
    palette: Vec<[u8; 4]>,
    fabric: Vec<[u8; 4]>,
}
impl Data {
    fn profile(&self, value: u32) -> Option<&Profile> {
        self.by_id[(value & 1023) as usize].map(|index| &self.blocks[index])
    }

    fn map_color(&self, name: &str, temperature: i32, humidity: i32, y: i32) -> Option<[u8; 4]> {
        let t = (temperature + crate::thermal::height_adjustment(y)).clamp(0, 15);
        let h = humidity.clamp(0, 15);
        self.maps.get(name)?.get((t + 16 * h) as usize).copied()
    }
}

fn data() -> Result<&'static Data, &'static String> {
    static DATA: OnceLock<Result<Data, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut data: Data = serde_json::from_str(include_str!("../../../data/block-debris24.json"))
            .map_err(|error| format!("Cannot load block factory properties: {error}"))?;
        if data.blocks.is_empty() || data.maps.values().any(|colors| colors.len() != 256) {
            return Err("Invalid block factory properties or climate color map".into());
        }
        data.by_id.resize(1024, None);
        for (index, profile) in data.blocks.iter().enumerate() {
            let entry = data
                .by_id
                .get_mut(usize::from(profile.id))
                .ok_or("Invalid block content ID")?;
            *entry = Some(index);
        }
        Ok(data)
    })
    .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    data().map(|_| ()).map_err(String::clone)
}

pub fn profile(value: u32) -> Option<&'static Profile> {
    data().ok()?.profile(value)
}
pub fn wood_bark_tile(id: u16) -> Option<u32> {
    match id {
        9 => Some(20),
        10 => Some(117),
        11 | 255 => Some(116),
        262 => Some(109),
        _ => None,
    }
}

pub fn is_leaf(value: u32) -> bool {
    profile(value).is_some_and(|p| p.leaf)
}
fn lerp_color(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).clamp(0., 255.) as u8
    })
}
fn variant<T>(values: &[T], bits: usize) -> Option<&T> {
    values.get(bits.checked_rem(values.len())?)
}

/// The texture and tint used by the terrain fallback for a block with palette data.
/// Stairs and slabs use the painted UVs in their own meshes.
pub fn terrain_paint(value: u32) -> Option<(u32, [f32; 4])> {
    let bits = (value >> 14) as usize;
    if bits == 0 && value & 1023 != 208 {
        return None;
    }
    let data = data().ok()?;
    let p = data.profile(value)?;
    let color = usize::try_from(*variant(p.colors.as_deref()?, bits)?).ok()?;
    let (slot, palette) = if p.factory == "CarpetBlock" {
        (p.default_slot, &data.fabric)
    } else {
        let slot = p
            .colored_slot
            .or_else(|| variant(&p.slots, bits).copied())?;
        (slot, &data.palette)
    };
    let [r, g, b, a] = *palette.get(color)?;
    Some((
        slot as u32,
        Color::srgba_u8(r, g, b, a).to_linear().to_f32_array(),
    ))
}
/// Temperature/humidity are the original seasonal shaft values, before height adjustment.
pub fn debris(
    value: u32,
    position: Vec3,
    strength: f32,
    temperature: i32,
    humidity: i32,
) -> Option<Spec> {
    let data = data().ok()?;
    let p = data.profile(value)?;
    let bits = (value >> 14) as usize;
    let cell = position.floor().as_ivec3();
    let mut color = [255; 4];
    let mut slot = if let Some(default) = p.slot_default {
        p.slot_exceptions
            .binary_search_by_key(&(bits as i32), |v| v[0])
            .map_or(default, |i| p.slot_exceptions[i][1])
    } else {
        *variant(&p.slots, bits)?
    };
    let mut scale = p.scale;
    let mut strength = strength;
    if let Some(colors) = &p.colors {
        let &i = variant(colors, bits)?;
        if i >= 0 {
            let palette = if p.factory == "CarpetBlock" {
                &data.fabric
            } else {
                &data.palette
            };
            color = *palette.get(i as usize)?;
            if let Some(colored) = p.colored_slot {
                slot = colored;
            }
        }
    }
    match p.factory.as_str() {
        "GrassBlock" => slot = 2,
        "GrassTrapBlock" | "TallGrassBlock" => {
            color = data.map_color("Grass", temperature, humidity, cell.y)?
        }
        "CottonBlock" | "RyeBlock" => {
            if *variant(p.wild.as_deref()?, bits)? {
                color = data.map_color("Grass", temperature, humidity, cell.y)?;
            }
        }
        "IvyBlock" => {
            slot = p.default_slot;
            color = data.map_color("Ivy", temperature, humidity, cell.y)?;
        }
        "ChristmasTreeBlock" => {
            slot = p.default_slot;
            color = data.map_color("SpruceLeaves", temperature, humidity, cell.y)?;
        }
        "LeavesBlock" => {
            if let Some(d) = &p.deciduous {
                let base = data.map_color(&d.map, temperature, humidity, cell.y)?;
                let progress = (bits & 7) as f32 / 7.;
                color = match (bits >> 3) & 3 {
                    3 => lerp_color(d.spring, base, progress),
                    1 => {
                        let h = sc_core::noise::hash(
                            cell.x
                                .wrapping_add(59i32.wrapping_mul(cell.y))
                                .wrapping_add(2497i32.wrapping_mul(cell.z))
                                as u32,
                        );
                        let autumn = lerp_color(d.autumn1, d.autumn2, h as f32 / 4.2949673e9);
                        let t = (progress * d.speed).min(1.);
                        let mut c = lerp_color(base, autumn, t);
                        let light = 1. + (d.lightening - 1.) * (1. - 2. * (t - 0.5).abs());
                        for v in &mut c[..3] {
                            *v = (f32::from(*v) * light).clamp(0., 255.) as u8;
                        }
                        c
                    }
                    2 => [255; 4],
                    _ => base,
                };
            } else {
                color = data.map_color(
                    if p.id == 14 {
                        "SpruceLeaves"
                    } else {
                        "TallSpruceLeaves"
                    },
                    temperature,
                    humidity,
                    cell.y,
                )?;
            }
        }
        "KelpBlock" | "SeagrassBlock" => {
            color = data.map_color(
                if p.factory == "KelpBlock" {
                    "Kelp"
                } else {
                    "Seagrass"
                },
                temperature,
                humidity,
                cell.y,
            )?;
            strength *= 0.75;
            slot = 104;
        }
        "SeaUrchinBlock" | "StarfishBlock" => {
            strength *= 0.75;
            slot = p.default_slot;
            color = [64, 64, 64, 255];
        }
        "BasePumpkinBlock" => {
            let &size = variant(p.sizes.as_deref()?, bits)?;
            strength *= 1.5;
            scale *= 0.2 + (1. - 0.2) * (f32::from(size) / 7.);
            color = if size == 7 {
                [255; 4]
            } else {
                [0, 128, 128, 255]
            };
            slot = p.default_slot;
        }
        "FallenLeavesBlock" => {
            let h = sc_core::noise::hash(
                cell.x
                    .wrapping_add(cell.y.wrapping_mul(59))
                    .wrapping_add(cell.z.wrapping_mul(2411)) as u32,
            );
            color = lerp_color(
                [128, 110, 110, 255],
                [255, 255, 220, 255],
                h as f32 / 4.2949673e9,
            );
        }
        "PressurePlateBlock" => {
            let &material = variant(p.materials.as_deref()?, bits)?;
            slot = *p.material_slots.as_ref()?.get(material)?;
        }
        "CarpetBlock" | "FenceBlock" | "FenceGateBlock" | "AttachedSignBlock"
        | "PostedSignBlock"
            if p.colors
                .as_ref()
                .is_none_or(|v| variant(v, bits).is_none_or(|&color| color < 0))
                || p.factory == "CarpetBlock" =>
        {
            slot = p.default_slot;
        }
        _ => {}
    }
    Some(Spec {
        strength,
        scale,
        color,
        slot,
    })
}
pub fn world_debris(world: &Terrain, value: u32, position: Vec3, strength: f32) -> Option<Spec> {
    let cell = position.floor().as_ivec3();
    let k = crate::terrain::key(cell);
    let (t, h) = world.chunks.get(&k).map_or((0, 0), |c| {
        c.climate[((cell.x & 15) + 16 * (cell.z & 15)) as usize]
    });
    debris(
        value,
        position,
        strength,
        (i32::from(t) + world.environment.season_temperature).max(0),
        (i32::from(h) + world.environment.season_humidity).max(0),
    )
}
pub fn verify() -> Result<serde_json::Value, String> {
    let profiles = data().map_err(String::clone)?;
    #[derive(Deserialize)]
    struct Input {
        value: u32,
        strength: f32,
        temperature: i32,
        humidity: i32,
        season_temperature: i32,
        season_humidity: i32,
        position: [f32; 3],
    }
    #[derive(Deserialize)]
    struct Case {
        input: Input,
        initial: Vec<crate::block_debris::Particle>,
        random: u64,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let reference: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("blockdebris24/factories.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut particles = 0;
    for c in &reference.cases {
        let input = &c.input;
        let pos = Vec3::from_array(input.position);
        let spec = debris(
            input.value,
            pos,
            input.strength,
            (input.temperature + input.season_temperature).max(0),
            (input.humidity + input.season_humidity).max(0),
        )
        .ok_or("Missing original block profile")?;
        let pool = crate::block_debris::Pool::new(42, pos, spec, 1.);
        particles += c.initial.len();
        if (pool.random.state() != c.random || pool.particles != c.initial)
            && differences.len() < 20
        {
            differences.push(format!(
                "value={} pos={:?} spec={:?}: {:?}",
                input.value,
                input.position,
                spec,
                pool.particles.iter().zip(&c.initial).find(|(a, b)| a != b)
            ));
        }
    }
    #[derive(Deserialize)]
    struct LeafCase {
        leaf: u32,
        source_leaf_type: bool,
        manual: bool,
        random_after: u64,
        explosions: Vec<crate::explosions::Request>,
    }
    #[derive(Deserialize)]
    struct LeafReference {
        cases: Vec<LeafCase>,
    }
    let leaves: LeafReference = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "blockdebris24/leaves.json"
    ))
    .map_err(|e| e.to_string())?;
    for c in &leaves.cases {
        let mut state = crate::lightning::State::new(42);
        let out = state
            .make(crate::lightning::Context {
                time: 2.,
                target: [0.5, 65., 0.5],
                manual: c.manual,
                listener_distance: 0.,
                bodies: &[],
                leaves: is_leaf(c.leaf),
                value: 3,
            })
            .ok_or_else(|| format!("No fixture strike for leaf {}", c.leaf))?;
        if is_leaf(c.leaf) != c.source_leaf_type
            || state.random.state() != c.random_after
            || out.pressure != c.explosions.first().map(|e| e.pressure)
        {
            differences.push(format!("leaf {} manual {}", c.leaf, c.manual));
        }
    }
    #[derive(Deserialize)]
    struct Air {
        old: u32,
        next: u32,
        random_before: u64,
        random_after: u64,
        particle_systems: usize,
    }
    let air: Air = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "blockdebris24/destruction.json"
    ))
    .map_err(|e| e.to_string())?;
    let mut world = crate::terrain::Terrain::new(42, true);
    world
        .chunks
        .insert(bevy::math::IVec2::ZERO, crate::terrain::Chunk::empty());
    let catalog =
        crate::catalog::Catalog::load(std::path::Path::new("assets")).map_err(|e| e.to_string())?;
    let mut spread = crate::spread::Spread::default();
    let before = serde_json::to_value(&spread).map_err(|error| error.to_string())?;
    spread.destroy(&mut world, &catalog, bevy::math::IVec3::new(0, 65, 0), 18);
    let after = serde_json::to_value(&spread).map_err(|error| error.to_string())?;
    if air.old != 0
        || world.value(bevy::math::IVec3::new(0, 65, 0)) & 1023 != air.next & 1023
        || air.random_before != air.random_after
        || air.particle_systems != 0
        || !spread.debris.is_empty()
        || before["block_drops"] != after["block_drops"]
    {
        differences.push("air destruction RNG/debris guard".into());
    }
    Ok(
        serde_json::json!({"registered_profiles":profiles.blocks.len(),"air_destruction_guard":true,"leaf_strikes":leaves.cases.len(),"factory_cases":reference.cases.len(),"particle_states":particles,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_all_registered_leaf_types() {
        let actual: Vec<_> = super::data()
            .unwrap()
            .blocks
            .iter()
            .filter(|p| p.leaf)
            .map(|p| p.id)
            .collect();
        assert_eq!(actual, [12, 13, 14, 225, 256, 263]);
    }
    #[test]
    fn original_virtual_fragment_factories() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
