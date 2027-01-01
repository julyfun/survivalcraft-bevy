//! Ordered simulation effects and the transport outbox.
use super::{
    entities::{Identities, PlayerProjection},
    *,
};
use sc_world::{
    blast::Effect,
    material_audio,
    protocol::ServerMessage,
};

#[derive(Resource, Default)]
pub(super) struct Outbox(pub Vec<(PlayerId, ServerMessage)>);

#[derive(Resource)]
pub(super) struct VisualSequence(u64);
impl Default for VisualSequence {
    fn default() -> Self {
        Self(1)
    }
}
impl VisualSequence {
    pub(super) fn allocate(&mut self) -> u64 {
        let id = self.0;
        self.0 += 1;
        id
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Audience<'w, 's> {
    connected: Res<'w, ConnectedPlayers>,
    identities: Res<'w, Identities>,
    projections: Query<'w, 's, &'static PlayerProjection>,
}
impl Audience<'_, '_> {
    fn positions(&self) -> impl Iterator<Item = (PlayerId, Option<Vec3>)> + '_ {
        self.connected.0.iter().map(|&id| {
            let position = self
                .identities
                .players
                .get(&id)
                .and_then(|&entity| self.projections.get(entity).ok())
                .map(|view| Vec3::from_array(view.0.position));
            (id, position)
        })
    }
    pub(super) fn blast(&self, outbox: &mut Outbox, mut effect: Effect) {
        if let Effect::Explosion {
            center, particles, ..
        } = &mut effect
        {
            sc_world::blast::sample_explosion_particles(
                *center,
                particles,
                sc_world::blast::MAX_EXPLOSION_PARTICLES,
            );
        }
        let origin = effect.position();
        outbox
            .0
            .extend(self.positions().filter_map(|(id, position)| {
                position
                    .filter(|at| at.distance_squared(origin) <= 160f32.powi(2))
                    .map(|_| (id, ServerMessage::BlastEffect(effect.clone())))
            }));
    }
    fn material(
        &self,
        outbox: &mut Outbox,
        sound: &material_audio::Sound,
        propagation_delay: bool,
    ) {
        outbox
            .0
            .extend(self.positions().filter_map(|(id, position)| {
                position.map(|position| {
                    (
                        id,
                        ServerMessage::MaterialSound(sound.for_listeners_with_delay(
                            std::iter::once(position),
                            propagation_delay,
                        )),
                    )
                })
            }));
    }
}
pub(super) fn blast(In(effect): In<Effect>, audience: Audience, mut outbox: ResMut<Outbox>) {
    audience.blast(&mut outbox, effect);
}
fn material(
    In((sound, delay)): In<(material_audio::Sound, bool)>,
    audience: Audience,
    mut outbox: ResMut<Outbox>,
) {
    audience.material(&mut outbox, &sound, delay);
}

fn pickables(
    mut items: ResMut<items::Pool>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut audio: ResMut<reactions::Audio>,
    audience: Audience,
    mut outbox: ResMut<Outbox>,
) -> Result<(), String> {
    for effect in std::mem::take(&mut items.0.effects) {
        if effect.kind == "pickup" {
            let sound = audio
                .0
                .get_or_insert_with(|| {
                    material_audio::State::new(rules.seed ^ 0x534d5049, rules.seed ^ 0x534d434c)
                })
                .fixed(
                    "Audio/PickableCollected".into(),
                    0.7,
                    -0.4,
                    Vec3::from_array(effect.position),
                    2.,
                    frame.game_time,
                );
            audience.material(&mut outbox, &sound, false);
            continue;
        }
        if let Some(id) = effect.player {
            outbox
                .0
                .push((id, ServerMessage::Effect(effect.kind.into())));
            continue;
        }
        let origin = Vec3::from_array(effect.position);
        for (id, position) in audience.positions() {
            let position = position.ok_or("Connected player is missing")?;
            if position.distance_squared(origin) < 36. {
                outbox
                    .0
                    .push((id, ServerMessage::Effect(effect.kind.into())));
            }
        }
    }
    Ok(())
}

pub(super) fn publish_pickables(world: &mut World) -> Result<(), String> {
    world
        .run_system_cached(pickables)
        .map_err(|error| format!("Pickable effect publication failed: {error}"))?
}

pub struct Debris {
    pub value: u32,
    pub position: Vec3,
    pub strength: f32,
    pub distance_origin: Vec3,
    pub radius: f32,
}
pub(super) fn debris(
    In((request, seed)): In<(Debris, u32)>,
    terrain: Res<Terrain>,
    time: Res<timeflow::WorldTime>,
    audience: Audience,
    mut outbox: ResMut<Outbox>,
    mut sequence: ResMut<VisualSequence>,
) -> bool {
    if request.value & 1023 == 0 {
        return false;
    }
    let Some(spec) = sc_world::block_properties::world_debris(
        &terrain,
        request.value,
        request.position,
        request.strength,
    ) else {
        return false;
    };
    let id = sequence.allocate();
    let event = Effect::Debris(sc_world::block_debris::Emission {
        id,
        value: request.value,
        position: request.position.to_array(),
        at: time.calendar.game_time,
        seed: sc_core::noise::hash(seed ^ id as u32 ^ (id >> 32) as u32 ^ 0x44454252),
        spec,
    });
    let radius_squared = request.radius * request.radius;
    outbox.0.extend(
        audience
            .positions()
            .filter(|(_, position)| {
                position
                    .is_none_or(|at| at.distance_squared(request.distance_origin) < radius_squared)
            })
            .map(|(id, _)| (id, ServerMessage::BlastEffect(event.clone()))),
    );
    true
}

pub(super) fn configure(app: &mut App) {
    app.init_resource::<Outbox>()
        .init_resource::<VisualSequence>();
}

pub(super) fn broadcast(world: &mut World, event: ServerMessage) {
    world.resource_scope(|world, mut outbox: Mut<Outbox>| {
        outbox.0.extend(
            world
                .resource::<ConnectedPlayers>()
                .0
                .iter()
                .map(|&id| (id, event.clone())),
        );
    });
}

pub(super) fn publish_blast(world: &mut World, effect: Effect) -> Result<(), String> {
    world
        .run_system_cached_with(blast, effect)
        .map_err(|error| format!("Blast effect publication failed: {error}"))
}

pub(super) fn publish_material(
    world: &mut World,
    sound: material_audio::Sound,
    propagation_delay: bool,
) -> Result<(), String> {
    world
        .run_system_cached_with(material, (sound, propagation_delay))
        .map_err(|error| format!("Material sound publication failed: {error}"))
}

pub(super) fn material_state(world: &mut World, seed: u32) -> &mut material_audio::State {
    world
        .resource_mut::<reactions::Audio>()
        .into_inner()
        .0
        .get_or_insert_with(|| material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c))
}

pub(super) fn publish_impact(
    world: &mut World,
    value: u32,
    position: Vec3,
    loudness: f32,
) -> Result<(), String> {
    let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
    let seed = world.resource::<Rules>().seed;
    if let Some(sound) = material_state(world, seed).impact(value, position, loudness, clock) {
        publish_material(world, sound, true)?;
    }
    Ok(())
}

pub(super) fn publish_debris(
    world: &mut World,
    seed: u32,
    request: Debris,
) -> Result<bool, String> {
    world
        .run_system_cached_with(debris, (request, seed))
        .map_err(|error| format!("Debris publication failed: {error}"))
}

pub(super) fn publish_body_hit(
    world: &mut World,
    seed: u32,
    pitch: f32,
    position: Vec3,
) -> Result<(), String> {
    let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
    let sound = world.resource_scope(|world, mut audio: Mut<reactions::Audio>| {
        let paths = &world
            .resource::<sc_world::combat::Profiles>()
            .data()
            .body_sounds;
        audio
            .0
            .get_or_insert_with(|| material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c))
            .select_paths(paths, 1., pitch, position, 4., clock)
    });
    if let Some(sound) = sound {
        publish_material(world, sound, false)?;
    }
    Ok(())
}

pub(super) fn publish_clothing(
    world: &mut World,
    change: physiology::ClothingEffect,
) -> Result<(), String> {
    use sc_world::clothing::Effect as Clothing;
    let mut error = None;
    for effect in change.effects {
        match effect {
            Clothing::Drop(value) => {
                let time = world.resource::<timeflow::WorldTime>().elapsed;
                items::spawn_pickable(world, value, 1, change.position, None, None, time);
            }
            Clothing::Message(text) => world
                .resource_mut::<Outbox>()
                .0
                .push((change.player, ServerMessage::Notification(text))),
            Clothing::Sound { directory, pitch } => {
                if let Err(reason) = publish_blast(
                    world,
                    Effect::Sound {
                        directory,
                        pitch,
                        position: change.position,
                        minimum: 4.,
                    },
                ) {
                    error.get_or_insert(reason);
                }
            }
            Clothing::Debris => {
                world
                    .resource_mut::<blast_runtime::Runtime>()
                    .unsupported
                    .insert("ClothingBreakDebris".into());
            }
        }
    }
    error.map_or(Ok(()), Err)
}

impl AuthorityWorld {
    pub(crate) fn player_sound(&mut self, id: PlayerId, eye: Vec3, clip: &str) {
        let clock = self.time().calendar.game_time;
        let seed = self.seed();
        let sound =
            material_state(&mut self.world, seed).fixed(clip.into(), 1., 0., eye, 0., clock);
        self.outbox_mut()
            .push((id, ServerMessage::MaterialSound(sound)));
    }

    pub fn outbox(&self) -> &Vec<(PlayerId, ServerMessage)> {
        &self.world.resource::<Outbox>().0
    }
    pub fn outbox_mut(&mut self) -> &mut Vec<(PlayerId, ServerMessage)> {
        &mut self.world.resource_mut::<Outbox>().into_inner().0
    }
    pub fn drain_outbox(&mut self) -> Vec<(PlayerId, ServerMessage)> {
        let mut messages = std::mem::take(&mut self.world.resource_mut::<Outbox>().0);
        messages.retain(|(id, _)| players::HUMAN_IDS.contains(id));
        messages
    }
    pub fn material_audio(&self) -> Option<&material_audio::State> {
        self.world.resource::<reactions::Audio>().0.as_ref()
    }
    pub fn restore_material_audio(&mut self, audio: Option<material_audio::State>) {
        self.world.resource_mut::<reactions::Audio>().0 = audio;
    }
    pub fn visual_sequence(&self) -> u64 {
        self.world.resource::<VisualSequence>().0
    }
    pub fn restore_visual_sequence(&mut self, next: u64) {
        self.world.insert_resource(VisualSequence(next));
    }
}
