//! Registry, per-creature component storage, and terrain view for extension brains.
use bevy::prelude::*;
use sc_mod_api::{
    BodyId as ApiBodyId, BrainComponent, BrainInput, BrainTickOutput, BrainWorld, MoveOrder,
    mod_seed_hash,
};
use sc_world::{block_properties, locomotion::BodyId, navigation, terrain::Terrain};
use std::{collections::BTreeMap, sync::Arc};

pub type BrainFactory = Arc<dyn Fn(u32) -> Box<dyn BrainComponent> + Send + Sync>;

/// Shared per-mod brain evaluator invoked once per frame with all active creatures.
pub trait BrainBatch: Send + Sync + 'static {
    fn mod_id(&self) -> &str;
    fn update_batch(
        &self,
        world: &dyn BrainWorld,
        inputs: &[BrainInput],
    ) -> Vec<BrainTickOutput>;
}

#[derive(Clone)]
pub enum BrainRegistration {
    Inline(BrainFactory),
    Batch(Arc<dyn BrainBatch>),
}

#[derive(Clone)]
pub struct BrainEntry {
    pub mod_id: String,
    pub registration: BrainRegistration,
}

#[derive(Resource, Clone, Default)]
pub struct BrainRegistry {
    templates: BTreeMap<String, Vec<BrainEntry>>,
}

impl BrainRegistry {
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    pub fn get(&self, template: &str) -> Option<&[BrainEntry]> {
        self.templates.get(template).map(Vec::as_slice)
    }

    pub fn register(
        &mut self,
        template: impl Into<String>,
        mod_id: impl Into<String>,
        factory: impl Fn(u32) -> Box<dyn BrainComponent> + Send + Sync + 'static,
    ) -> Result<(), String> {
        let template = template.into();
        let list = self.templates.entry(template.clone()).or_default();
        if list.len() >= usize::from(u8::MAX) {
            return Err(format!("Too many mod brains registered for {template}"));
        }
        list.push(BrainEntry {
            mod_id: mod_id.into(),
            registration: BrainRegistration::Inline(Arc::new(factory)),
        });
        Ok(())
    }

    pub fn register_batch(
        &mut self,
        template: impl Into<String>,
        batch: Arc<dyn BrainBatch>,
    ) -> Result<(), String> {
        let template = template.into();
        let list = self.templates.entry(template.clone()).or_default();
        if list.len() >= usize::from(u8::MAX) {
            return Err(format!("Too many mod brains registered for {template}"));
        }
        list.push(BrainEntry {
            mod_id: batch.mod_id().to_owned(),
            registration: BrainRegistration::Batch(batch),
        });
        Ok(())
    }
}

pub enum SlotKind {
    Inline(Box<dyn BrainComponent>),
    Batch(Arc<dyn BrainBatch>),
}

pub struct ModBrainSlot {
    pub mod_id: String,
    pub seed: u32,
    pub importance: f32,
    pub last_move: Option<MoveOrder>,
    pub pending_dt: f32,
    pub ticked: bool,
    pub kind: SlotKind,
}

#[derive(Component, Default)]
pub struct ModBrains {
    pub slots: Vec<ModBrainSlot>,
    pub last_attacker: Option<ApiBodyId>,
}

impl ModBrains {
    pub fn from_entries(entries: &[BrainEntry], base_seed: u32) -> Self {
        let slots = entries
            .iter()
            .map(|entry| {
                let seed = base_seed ^ mod_seed_hash(&entry.mod_id);
                let kind = match &entry.registration {
                    BrainRegistration::Inline(factory) => SlotKind::Inline(factory(seed)),
                    BrainRegistration::Batch(batch) => SlotKind::Batch(batch.clone()),
                };
                ModBrainSlot {
                    mod_id: entry.mod_id.clone(),
                    seed,
                    importance: 0.,
                    last_move: None,
                    pending_dt: 0.,
                    ticked: false,
                    kind,
                }
            })
            .collect();
        Self {
            slots,
            last_attacker: None,
        }
    }
}

pub(super) struct TerrainWorld<'a>(pub &'a Terrain);

impl BrainWorld for TerrainWorld<'_> {
    fn block(&self, x: i32, y: i32, z: i32) -> u32 {
        self.0.value(IVec3::new(x, y, z))
    }

    fn top_height(&self, x: i32, z: i32) -> i32 {
        self.0.top_height(x, z)
    }

    fn is_log(&self, x: i32, y: i32, z: i32) -> bool {
        block_properties::wood_bark_tile((self.block(x, y, z) & 1023) as u16).is_some()
    }

    fn is_leaf(&self, x: i32, y: i32, z: i32) -> bool {
        block_properties::is_leaf(self.block(x, y, z))
    }

    fn is_collidable(&self, x: i32, y: i32, z: i32) -> bool {
        navigation::block(self.block(x, y, z)).collidable
    }
}

pub(super) fn to_api_id(id: BodyId) -> ApiBodyId {
    match id {
        BodyId::Player(id) => ApiBodyId::Player(id),
        BodyId::Creature(id) => ApiBodyId::Creature(id),
    }
}

pub(super) fn from_api_id(id: ApiBodyId) -> BodyId {
    match id {
        ApiBodyId::Player(id) => BodyId::Player(id),
        ApiBodyId::Creature(id) => BodyId::Creature(id),
    }
}

pub(super) fn finite3(v: [f32; 3]) -> bool {
    v.iter().all(|c| c.is_finite())
}
