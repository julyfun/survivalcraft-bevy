use bevy::{prelude::*, render::render_resource::Face};
use sc_client::options::GraphicsOptions;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub enum Geometry {
    Cube,
    Fluid,
}

pub struct FragmentOverride {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub fragment: Handle<Shader>,
}

#[derive(Default)]
pub struct FragmentOverrides {
    registered: Vec<FragmentOverride>,
}

impl FragmentOverrides {
    pub fn register(&mut self, entry: FragmentOverride) {
        self.registered.push(entry);
    }

    pub fn selected(&self, graphics: &GraphicsOptions) -> Option<Handle<Shader>> {
        self.registered
            .iter()
            .rev()
            .find(|entry| graphics.selected(entry.option).id == entry.enabled_value)
            .map(|entry| entry.fragment.clone())
    }
}

#[derive(Resource, Default)]
pub struct TerrainOverrides(pub FragmentOverrides);

#[derive(Resource, Default)]
pub struct HorizonOverrides(pub FragmentOverrides);

pub struct SurfaceLayer {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub geometry: Geometry,
    pub matches: fn(u16) -> bool,
    pub fragment: Handle<Shader>,
    pub alpha: AlphaMode,
    pub cull: Option<Face>,
}

// Fog ownership uses the first surface, so every ground layer must sort before fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LayerId {
    Opaque,
    Cutout,
    Plugin(u8),
    PackWater,
    Fire,
}

pub(super) const PACK_WATER_ROUTE: u8 = u8::MAX;

#[derive(Resource, Default)]
pub struct SurfaceLayers {
    registered: Vec<SurfaceLayer>,
    natural_tint_rules: Vec<(&'static str, &'static str)>,
    enabled: Vec<u8>,
    pack_water: bool,
    pub(super) routes: Arc<SurfaceRoutes>,
}

impl SurfaceLayers {
    /// Reserve an exact contents/data pair for a separate world model before meshing.
    pub fn register_scene_value(&mut self, value: u32) {
        Arc::make_mut(&mut self.routes).scene_values.push(value);
    }

    pub fn register_natural_tint(&mut self, option: &'static str, enabled_value: &'static str) {
        self.natural_tint_rules.push((option, enabled_value));
    }

    pub fn natural_tint(&self) -> bool {
        self.routes.natural_tint
    }

    pub fn natural_tint_for(&self, graphics: &GraphicsOptions) -> bool {
        self.natural_tint_rules
            .iter()
            .any(|&(opt, val)| graphics.is_selected(opt, val))
    }

    pub fn register(&mut self, layer: SurfaceLayer) {
        assert!(
            self.registered.len() < usize::from(PACK_WATER_ROUTE - 1),
            "too many terrain layers"
        );
        self.registered.push(layer);
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (u8, &SurfaceLayer)> + Clone {
        self.registered
            .iter()
            .enumerate()
            .map(|(i, layer)| ((i + 1) as u8, layer))
    }

    pub(super) fn update(
        &mut self,
        graphics: &GraphicsOptions,
        pack_water: bool,
        leaf_sprigs: bool,
    ) -> Option<[bool; 1024]> {
        let lush_foliage = graphics.is_selected(
            sc_client::options::FOLIAGE,
            sc_client::options::FOLIAGE_LUSH.id,
        );
        let leaf_sprigs = lush_foliage && leaf_sprigs;
        let natural_tint = self.natural_tint_for(graphics);
        let active = self
            .iter()
            .filter(|(_, l)| graphics.selected(l.option).id == l.enabled_value);
        if self.pack_water == pack_water
            && self.routes.lush_foliage == lush_foliage
            && self.routes.leaf_sprigs == leaf_sprigs
            && self.routes.natural_tint == natural_tint
            && active
                .clone()
                .map(|(id, _)| id)
                .eq(self.enabled.iter().copied())
        {
            return None;
        }
        let mut routes = SurfaceRoutes {
            scene_values: self.routes.scene_values.clone(),
            lush_foliage,
            leaf_sprigs,
            natural_tint,
            ..default()
        };
        let mut enabled = Vec::new();
        for (id, layer) in active {
            let table = match layer.geometry {
                Geometry::Cube => &mut routes.cube,
                Geometry::Fluid => &mut routes.fluid,
            };
            for (block, slot) in table.iter_mut().enumerate() {
                if (layer.matches)(block as u16) {
                    assert_eq!(
                        *slot, 0,
                        "conflicting {:?} layers for block {block} in {} and {}",
                        layer.geometry,
                        self.registered[usize::from(*slot) - 1].option,
                        layer.option
                    );
                    *slot = id;
                }
            }
            enabled.push(id);
        }
        if pack_water {
            for (block, slot) in routes.fluid.iter_mut().enumerate() {
                if sc_world::fluids::is_water(block as u16) {
                    *slot = PACK_WATER_ROUTE;
                }
            }
        }
        let prev = &self.routes;
        let lush_changed = prev.lush_foliage != routes.lush_foliage;
        let sprigs_changed = prev.leaf_sprigs != routes.leaf_sprigs;
        let tint_changed = prev.natural_tint != routes.natural_tint;
        let affected = std::array::from_fn(|i| {
            let id = i as u16;
            prev.cube[i] != routes.cube[i]
                || prev.fluid[i] != routes.fluid[i]
                || (sprigs_changed && crate::leaves::supported(u32::from(id)))
                || (lush_changed
                    && (id == 8
                        || matches!(id, 131 | 232 | 233 | 244)
                        || sc_world::raycast::cross(id)
                        || crate::leaves::supported(u32::from(id))))
                || (tint_changed && super::uses_natural_tint(id))
        });
        self.routes = Arc::new(routes);
        self.enabled = enabled;
        self.pack_water = pack_water;
        affected.iter().any(|&changed| changed).then_some(affected)
    }
}

// Zero keeps the original material. Plugin IDs follow registration order starting at one.
#[derive(Clone)]
pub(crate) struct SurfaceRoutes {
    pub(super) scene_values: Vec<u32>,
    pub(super) cube: [u8; 1024],
    pub(super) fluid: [u8; 1024],
    pub(crate) lush_foliage: bool,
    pub(crate) leaf_sprigs: bool,
    pub(crate) natural_tint: bool,
}

impl Default for SurfaceRoutes {
    fn default() -> Self {
        Self {
            scene_values: Vec::new(),
            cube: [0; 1024],
            fluid: [0; 1024],
            lush_foliage: false,
            leaf_sprigs: false,
            natural_tint: false,
        }
    }
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "web-preview")))]
impl LayerId {
    pub(super) fn code(self) -> u16 {
        match self {
            Self::Opaque => 0,
            Self::Cutout => 1,
            Self::Plugin(id) => u16::from(id) + 1,
            Self::Fire => 257,
            Self::PackWater => 258,
        }
    }

    pub(super) fn from_code(code: u16) -> Self {
        match code {
            0 => Self::Opaque,
            1 => Self::Cutout,
            2..=255 => Self::Plugin((code - 1) as u8),
            257 => Self::Fire,
            258 => Self::PackWater,
            _ => panic!("invalid terrain layer {code}"),
        }
    }
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "web-preview")))]
impl SurfaceRoutes {
    pub(super) fn sparse(&self) -> Vec<u16> {
        let mut rules = Vec::new();
        for (kind, table) in [(0, &self.cube), (1, &self.fluid)] {
            for (block, &id) in table.iter().enumerate() {
                if id != 0 {
                    rules.extend([kind, block as u16, u16::from(id)]);
                }
            }
        }
        if self.lush_foliage || self.leaf_sprigs || self.natural_tint {
            let flags = u16::from(self.lush_foliage)
                | (u16::from(self.leaf_sprigs) << 1)
                | (u16::from(self.natural_tint) << 2);
            rules.extend([2, 0, flags]);
        }
        rules
    }

    pub(super) fn from_sparse(rules: &[u16]) -> Self {
        let mut routes = Self::default();
        for &[kind, block, id] in rules.as_chunks::<3>().0 {
            let table = match kind {
                0 => &mut routes.cube,
                1 => &mut routes.fluid,
                2 => {
                    routes.lush_foliage = id & 1 != 0;
                    routes.leaf_sprigs = id & 2 != 0;
                    routes.natural_tint = id & 4 != 0;
                    continue;
                }
                _ => panic!("invalid terrain geometry {kind}"),
            };
            table[block as usize] = id as u8;
        }
        routes
    }
}
