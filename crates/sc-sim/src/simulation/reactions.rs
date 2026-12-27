//! Ordered perception/retaliation callbacks mutate canonical creature components.
use super::{entities::*, *};
use sc_world::{
    creature_chase,
    creature_navigation,
    creatures::CreatureDefs,
    herding::{Response, Signal},
    material_audio,
    pickables,
};
use crate::creature_reactions::{VoiceCall, select_voice};

pub enum Operation {
    Whistle { player: PlayerId, position: Vec3 },
    Noise {
        source: Option<BodyId>,
        position: Vec3,
        loudness: f32,
        range: f32,
    },
    Attacked {
        creature: u64,
        attacker: BodyId,
        position: Vec3,
        frame: Option<creature_chase::Body>,
    },
    Removed {
        id: BodyId,
        last: Option<creature_chase::Body>,
    },
    Herd {
        caller: u64,
        target: creature_chase::Body,
        time: f32,
        persistent: bool,
    },
    Food(Vec<pickables::Event>),
    Voice {
        creature: u64,
        call: VoiceCall,
    },
    Tone {
        tone: Option<(String, f32, f32)>,
        position: Vec3,
    },
    Wings {
        position: Vec3,
        pitch: f32,
    },
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Operation>);
#[derive(Resource, Default)]
pub struct Audio(pub Option<material_audio::State>);
/// Listener positions supplied by isolated parity fixtures.
#[derive(Resource, Default)]
struct Audience(Option<BTreeMap<PlayerId, Vec3>>);
#[derive(Resource, Default)]
pub struct Events {
    pub sounds: Vec<(PlayerId, material_audio::Sound)>,
    pub save: bool,
    pub error: Option<String>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReactionStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Audience>();
    app.init_resource::<Requests>()
        .init_resource::<Audio>()
        .init_resource::<Events>()
        .init_schedule(ReactionStep)
        .add_systems(ReactionStep, process);
    app.add_systems(
        AuthorityStep,
        (collect_food, process)
            .chain()
            .in_set(FixturePhase::Reactions),
    );
}

/// Original callbacks run immediately while unrelated queued reactions stay queued.
pub(super) fn apply(world: &mut World, operation: Operation) -> Events {
    let pending = std::mem::take(&mut world.resource_mut::<Requests>().0);
    let previous = std::mem::take(&mut *world.resource_mut::<Events>());
    world.resource_mut::<Requests>().0.push(operation);
    world.run_schedule(ReactionStep);
    let events = std::mem::take(&mut *world.resource_mut::<Events>());
    world.resource_mut::<Requests>().0 = pending;
    *world.resource_mut::<Events>() = previous;
    events
}

pub(super) fn publish_resident(world: &mut World, operation: Operation) -> Result<(), String> {
    residents::set_creature_order(world, false)?;
    let events = apply(world, operation);
    world.resource_mut::<effects::Outbox>().0.extend(
        events
            .sounds
            .into_iter()
            .map(|(player, sound)| (player, sc_world::protocol::ServerMessage::MaterialSound(sound))),
    );
    world.resource_mut::<SaveRequest>().record(events.save);
    events.error.map_or(Ok(()), Err)
}

fn collect_food(mut pool: ResMut<items::Pool>, mut requests: ResMut<Requests>) {
    if !pool.0.events.is_empty() {
        requests
            .0
            .push(Operation::Food(std::mem::take(&mut pool.0.events)));
    }
}

pub(super) fn dispatch_food(world: &mut World) -> Result<(), String> {
    let messages = std::mem::take(&mut world.resource_mut::<items::Pool>().0.events);
    if messages.is_empty() {
        return Ok(());
    }
    publish_resident(world, Operation::Food(messages))
}

type Data = (
    &'static Identity,
    &'static CreatureIdentity,
    &'static PhysicalBody,
    &'static Life,
    &'static CreatureFacing,
    &'static mut CreatureBehavior,
    &'static CreatureProjection,
    Option<&'static BodyPending>,
    Option<&'static mut mod_brains::ModBrains>,
);
type Creatures<'w, 's> = Query<'w, 's, Data, With<Simulated>>;
fn navigation(
    behavior: &mut CreatureBehavior,
    seed: u32,
    yaw: f32,
) -> &mut creature_navigation::State {
    behavior.navigation.get_or_insert_with(|| {
        creature_navigation::State::new(seed ^ 0x50494c54, seed ^ 0x4c4f434f, yaw)
    })
}
struct Context<'a> {
    rules: &'a Rules,
    defs: &'a CreatureDefs,
    identities: &'a Identities,
    spatial: &'a sc_world::body_space::BodySpace,
}
fn herd_help(
    creatures: &mut Creatures,
    context: &Context,
    caller: u64,
    target: &creature_chase::Body,
    time: f32,
    persistent: bool,
) -> bool {
    let group = creatures
        .iter()
        .find(|(identity, ..)| identity.id == BodyId::Creature(caller))
        .and_then(|(_, kind, ..)| context.defs.milking.get(&kind.model))
        .and_then(|p| p.herd.as_ref());
    let Some(group) = group else {
        return false;
    };
    let mut save = false;
    // Recruitment has no RNG and includes dead/cold bodies, as in the source.
    for (identity, kind, body, _, facing, mut behavior, _, _, _) in creatures.iter_mut() {
        let Some(herd) = context
            .defs
            .milking
            .get(&kind.model)
            .and_then(|p| p.herd.as_ref())
        else {
            continue;
        };
        let busy = behavior
            .navigation
            .as_ref()
            .and_then(|n| n.chase.as_ref())
            .is_some_and(|c| c.target.is_some());
        if !sc_world::milking::recruit(
            &group.name,
            herd,
            context.defs.chase_profile(&kind.model).is_some(),
            busy,
            (Vec3::from_array(body.body.position) - target.position).to_array(),
        ) {
            continue;
        }
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        let seed = context.rules.seed ^ id as u32;
        navigation(&mut behavior, seed, facing.0)
            .chase
            .get_or_insert_with(|| creature_chase::State::new(seed ^ 0x43484153))
            .attack(target, 20., time, persistent);
        save = true;
    }
    save
}
fn attacked(
    creatures: &mut Creatures,
    context: &Context,
    id: u64,
    attacker: BodyId,
    position: Vec3,
    frame: Option<&creature_chase::Body>,
) -> bool {
    let save = frame.is_some_and(|frame| herd_help(creatures, context, id, frame, 30., false));
    let Some(&entity) = context.identities.creatures.get(&id) else {
        return save;
    };
    let Ok((_, kind, _, _, facing, mut behavior, _, _, mod_brains)) = creatures.get_mut(entity)
    else {
        return save;
    };
    if let Some(mut mb) = mod_brains {
        mb.last_attacker = Some(mod_brains::to_api_id(attacker));
    }
    let run = context
        .defs
        .fear
        .get(&kind.model)
        .is_some_and(|p| p.run);
    let chase = context.defs.chase_profile(&kind.model);
    let swim = context
        .defs
        .escape
        .get(&kind.model)
        .is_some_and(|p| p.swim);
    if !run && chase.is_none() && !swim {
        return save;
    }
    let seed = context.rules.seed ^ id as u32;
    let n = navigation(&mut behavior, seed, facing.0);
    if run {
        n.fear
            .get_or_insert_with(|| sc_world::creature_fear::State::new(seed ^ 0x46454152))
            .attacked(attacker, position);
    }
    if swim {
        n.swim_escape
            .get_or_insert_with(|| sc_world::creature_escape::Swim::new(seed ^ 0x53574d41))
            .attacked(attacker, position);
    }
    if let (Some(profile), Some(frame)) = (chase, frame) {
        n.chase
            .get_or_insert_with(|| creature_chase::State::new(seed ^ 0x43484153))
            .attacked(profile, frame);
    }
    save
}
fn noise(
    creatures: &mut Creatures,
    context: &Context,
    source: Option<BodyId>,
    position: Vec3,
    loudness: f32,
    range: f32,
) {
    if loudness < 0.25 {
        return;
    }
    for id in context.spatial.around(position, range) {
        if Some(id) == source {
            continue;
        }
        let BodyId::Creature(id) = id else {
            continue;
        };
        let Some(&entity) = context.identities.creatures.get(&id) else {
            continue;
        };
        let Ok((_, kind, body, life, facing, mut behavior, _, pending, _)) =
            creatures.get_mut(entity)
        else {
            continue;
        };
        let delta = Vec3::from_array(body.body.position) - position;
        if pending.is_some() || sc_world::navigation::dot(delta, delta) >= range * range {
            continue;
        }
        let run = context
            .defs
            .fear
            .get(&kind.model)
            .is_some_and(|p| p.run);
        let fly = context
            .defs
            .escape
            .get(&kind.model)
            .is_some_and(|p| p.fly);
        let drive = loudness >= 0.5 && context.defs.whistle.get(&kind.model) == Some(&Response::Drive);
        if !run && !fly && !drive {
            continue;
        }
        let seed = context.rules.seed ^ id as u32;
        let n = navigation(&mut behavior, seed, facing.0);
        if drive {
            let limit = 12. + 3. * n.pilot_random.unit();
            n.signal = Some(Signal::drive(n.signal, delta, limit));
        }
        if run {
            n.fear
                .get_or_insert_with(|| sc_world::creature_fear::State::new(seed ^ 0x46454152))
                .hear(position, loudness);
        }
        if fly {
            n.fly_escape
                .get_or_insert_with(|| sc_world::creature_escape::Fly::new(seed ^ 0x464c5941))
                .hear(life.health, loudness);
        }
    }
}
fn whistle(
    creatures: &mut Creatures,
    context: &Context,
    player: PlayerId,
    position: Vec3,
    time: f64,
) {
    noise(
        creatures,
        context,
        Some(BodyId::Player(player)),
        position,
        0.5,
        30.,
    );
    let mut nearest = f32::INFINITY;
    let mut candidates = Vec::new();
    for id in context.spatial.around(position, 64.) {
        let BodyId::Creature(id) = id else { continue };
        let Some(&entity) = context.identities.creatures.get(&id) else {
            continue;
        };
        let Ok((_, kind, body, life, _, behavior, _, None, _)) = creatures.get(entity) else {
            continue;
        };
        if life.health <= 0.
            || context.defs.whistle.get(&kind.model) != Some(&Response::Summon)
            || behavior
                .navigation
                .as_ref()
                .is_some_and(|n| n.signal.is_some())
        {
            continue;
        }
        let delta = Vec3::from_array(body.body.position) - position;
        let distance = delta.length();
        if distance > 4. && delta.xz().length_squared() <= 64. * 64. {
            nearest = nearest.min(distance);
            candidates.push((entity, id, distance));
        }
    }
    for (entity, id, distance) in candidates {
        if distance < nearest + 4.
            && let Ok((_, _, _, _, facing, mut behavior, ..)) = creatures.get_mut(entity)
        {
            navigation(&mut behavior, context.rules.seed ^ id as u32, facing.0).signal =
                Some(Signal::Summon {
                    player,
                    start: time + 0.5,
                    rest: 0.,
                });
        }
    }
}
fn removed(creatures: &mut Creatures, id: BodyId, last: Option<&creature_chase::Body>) {
    let api_id = mod_brains::to_api_id(id);
    for (_, _, _, _, _, mut behavior, _, _, mod_brains) in creatures.iter_mut() {
        if let Some(mut mb) = mod_brains
            && mb.last_attacker == Some(api_id)
        {
            mb.last_attacker = None;
        }
        if let Some(n) = behavior.navigation.as_mut() {
            if let Some(fear) = n.fear.as_mut() {
                fear.entity_removed(id);
            }
            if let Some(chase) = n.chase.as_mut() {
                chase.entity_removed(id, last);
            }
        }
    }
}
fn food(creatures: &mut Creatures, context: &Context, events: Vec<pickables::Event>) {
    for event in events {
        for (identity, kind, body, _, facing, mut behavior, _, _, _) in creatures.iter_mut() {
            let name = kind.model.as_str();
            let Some(profile) = context.defs.animal_food.get(name) else {
                continue;
            };
            if !context
                .defs
                .behavior
                .get(name)
                .is_some_and(|p| p.walk && p.look)
            {
                continue;
            }
            let BodyId::Creature(id) = identity.id else {
                continue;
            };
            let seed = context.rules.seed ^ id as u32;
            let n = navigation(&mut behavior, seed, facing.0);
            let eater = n
                .eating
                .get_or_insert_with(|| sc_world::animal_eating::State::new(seed ^ 0x45415450));
            match event {
                pickables::Event::Added {
                    id,
                    value,
                    position,
                } => eater.added(
                    id,
                    value,
                    Vec3::from_array(position),
                    Vec3::from_array(body.body.position),
                    profile,
                ),
                pickables::Event::Removed(id) => eater.removed(id),
            }
        }
    }
}
fn tone_paths(defs: &CreatureDefs, tone: (String, f32, f32)) -> Option<(&[String], f32, f32)> {
    let (directory, pitch, minimum) = tone;
    let paths = defs
        .fear_directories
        .get(&directory)
        .or_else(|| defs.behavior_directories.get(&directory))?;
    Some((paths, pitch, minimum))
}
struct SoundContext<'a> {
    frame: &'a Frame,
    rules: &'a Rules,
    defs: &'a CreatureDefs,
    audience: &'a BTreeMap<PlayerId, Vec3>,
    audio: &'a mut Audio,
    events: &'a mut Events,
}
struct Clip<'a> {
    paths: &'a [String],
    volume: f32,
    pitch: f32,
    position: Vec3,
    minimum: f32,
    delay: bool,
}
impl SoundContext<'_> {
    fn play(&mut self, clip: Clip<'_>) {
        let Clip {
            paths,
            volume,
            pitch,
            position,
            minimum,
            delay,
        } = clip;
        let audio = self.audio.0.get_or_insert_with(|| {
            material_audio::State::new(self.rules.seed ^ 0x534d5049, self.rules.seed ^ 0x534d434c)
        });
        if let Some(sound) = audio.select_paths(
            paths,
            volume,
            pitch,
            position,
            minimum,
            self.frame.game_time,
        ) {
            for (&id, &at) in self.audience {
                self.events.sounds.push((
                    id,
                    sound.for_listeners_with_delay(std::iter::once(at), delay),
                ));
            }
        }
    }
    fn tone(&mut self, tone: Option<(String, f32, f32)>, position: Vec3) {
        if let Some((paths, pitch, minimum)) = tone.and_then(|tone| tone_paths(self.defs, tone)) {
            self.play(Clip {
                paths,
                volume: 1.,
                pitch,
                position,
                minimum,
                delay: false,
            });
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Resources<'w> {
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    catalog: Res<'w, Catalog>,
    identities: Res<'w, Identities>,
    spatial: Res<'w, SpatialIndex>,
    audio: ResMut<'w, Audio>,
    events: ResMut<'w, Events>,
    requests: ResMut<'w, Requests>,
}
fn process(
    resources: Resources,
    mut creatures: Creatures,
    players: Query<(&Identity, &PlayerProjection), With<Simulated>>,
    fixture_audience: Res<Audience>,
) {
    let Resources {
        frame,
        rules,
        catalog,
        identities,
        spatial,
        mut audio,
        mut events,
        mut requests,
    } = resources;
    *events = Events::default();
    if !frame.game_time.is_finite() || !frame.age.is_finite() {
        events.error = Some("Creature reactions require finite clocks".into());
        requests.0.clear();
        return;
    }
    let has_audio = requests.0.iter().any(|op| {
        matches!(
            op,
            Operation::Voice { .. } | Operation::Tone { .. } | Operation::Wings { .. }
        )
    });
    let listeners: BTreeMap<_, _> = if has_audio {
        players
            .iter()
            .filter_map(|(identity, view)| {
                let BodyId::Player(id) = identity.id else {
                    return None;
                };
                Some((id, Vec3::from_array(view.0.position)))
            })
            .collect()
    } else {
        BTreeMap::new()
    };
    let audience = fixture_audience.0.as_ref().unwrap_or(&listeners);
    let context = Context {
        rules: &rules,
        defs: &catalog.creatures,
        identities: &identities,
        spatial: &spatial.0,
    };
    for operation in requests.0.drain(..) {
        match operation {
            Operation::Whistle { player, position } => {
                whistle(&mut creatures, &context, player, position, frame.game_time);
            }
            Operation::Noise {
                source,
                position,
                loudness,
                range,
            } => {
                if !position.is_finite()
                    || !loudness.is_finite()
                    || !range.is_finite()
                    || range < 0.
                {
                    events.error =
                        Some("Creature noise must be finite with nonnegative range".into());
                    break;
                }
                noise(&mut creatures, &context, source, position, loudness, range);
            }
            Operation::Attacked {
                creature,
                attacker,
                position,
                frame,
            } => {
                events.save |= attacked(
                    &mut creatures,
                    &context,
                    creature,
                    attacker,
                    position,
                    frame.as_ref(),
                )
            }
            Operation::Removed { id, last } => removed(&mut creatures, id, last.as_ref()),
            Operation::Herd {
                caller,
                target,
                time,
                persistent,
            } => {
                events.save |=
                    herd_help(&mut creatures, &context, caller, &target, time, persistent)
            }
            Operation::Food(messages) => food(&mut creatures, &context, messages),
            Operation::Voice { creature, call } => {
                let Some(&entity) = identities.creatures.get(&creature) else {
                    continue;
                };
                let Ok((_, kind, _, _, facing, mut behavior, projection, _, _)) =
                    creatures.get_mut(entity)
                else {
                    continue;
                };
                let seed = rules.seed ^ creature as u32;
                let n = navigation(&mut behavior, seed, facing.0);
                let tone = select_voice(
                    &catalog.creatures,
                    &mut n.voice,
                    seed ^ 0x564f4943,
                    &kind.model,
                    call,
                    frame.game_time,
                );
                SoundContext {
                    frame: &frame,
                    rules: &rules,
                    defs: &catalog.creatures,
                    audience,
                    audio: &mut audio,
                    events: &mut events,
                }
                .tone(tone, Vec3::from_array(projection.0.position));
            }
            Operation::Tone { tone, position } => SoundContext {
                frame: &frame,
                rules: &rules,
                defs: &catalog.creatures,
                audience,
                audio: &mut audio,
                events: &mut events,
            }
            .tone(tone, position),
            Operation::Wings { position, pitch } => SoundContext {
                frame: &frame,
                rules: &rules,
                defs: &catalog.creatures,
                audience,
                audio: &mut audio,
                events: &mut events,
            }
            .play(Clip {
                paths: &catalog.creatures.escape_wings,
                volume: 0.8,
                pitch,
                position,
                minimum: 3.,
                delay: true,
            }),
        }
    }
}
pub struct Batch {
    pub operations: Vec<Operation>,
    pub creatures: residents::CreatureInput,
    pub audience: BTreeMap<PlayerId, Vec3>,
}
pub struct Output {
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}
impl AuthorityWorld {
    pub fn forget_attacker(&mut self, rules: Rules, id: BodyId) -> Result<(), String> {
        let last = brains::body_frame(&self.world, id);
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        publish_resident(&mut self.world, Operation::Removed { id, last })
    }

    pub fn publish_reaction(
        &mut self,
        rules: Rules,
        operation: Operation,
    ) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        publish_resident(&mut self.world, operation)
    }

    pub fn reactions(
        &mut self,
        frame: Frame,
        rules: Rules,
        batch: Batch,
    ) -> Result<Output, String> {
        let residents = self.enter_creatures(batch.creatures, false)?;
        self.world.insert_resource(frame);
        self.world.insert_resource(rules);
        self.world.insert_resource(Requests(batch.operations));
        self.world.insert_resource(Audience(Some(batch.audience)));
        self.world.run_schedule(ReactionStep);
        let _creatures = self.finish_creatures(residents, true, false)?;
        self.world.resource_mut::<Audience>().0 = None;
        let mut events = std::mem::take(&mut *self.world.resource_mut::<Events>());
        self.outbox_mut().extend(
            events.sounds.drain(..).map(|(player, sound)| {
                (player, sc_world::protocol::ServerMessage::MaterialSound(sound))
            }),
        );
        Ok(Output {
            creatures: _creatures,
            events,
        })
    }
}

#[cfg(test)]
#[path = "reactions_tests.rs"]
mod tests;
