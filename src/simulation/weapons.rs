//! Canonical weapon sessions, ordered aim kernels and projectile creation.
//! Terrain obstruction is resolved inside the same source-state transaction.
use super::{entities::*, *};
use crate::{
    noise::Random,
    projectiles::Projectile,
    weapon_aim::{self, Phase, State},
};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct WeaponStep;
#[derive(Clone, Copy)]
pub enum Operation {
    Update,
    Cancel,
}
pub struct Request {
    pub player: PlayerId,
    pub operation: Operation,
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Request>);
pub enum Effect {
    Sound {
        player: PlayerId,
        cue: weapon_aim::Sound,
        eye: Vec3,
    },
    Notice {
        player: PlayerId,
        notice: weapon_aim::Notice,
    },
    Noise {
        position: Vec3,
        loudness: f32,
        range: f32,
    },
    Smoke {
        player: PlayerId,
        position: Vec3,
        direction: Vec3,
    },
    Moan {
        position: Vec3,
        pitch: f32,
    },
}
#[derive(Resource, Default)]
pub struct Events {
    pub results: Vec<(PlayerId, Result<bool, String>)>,
    pub effects: Vec<Effect>,
    pub save_requested: bool,
}
#[derive(Resource)]
pub struct Randoms {
    pub weapons: [Random; 3],
    pub throwing: Option<Random>,
}
impl Default for Randoms {
    fn default() -> Self {
        Self {
            weapons: std::array::from_fn(|_| Random::new(0)),
            throwing: None,
        }
    }
}
#[derive(Resource)]
pub struct Launcher {
    pub next: u64,
    pub bombs: BTreeSet<u64>,
    /// Untouched legacy objects cross the adapter by move. The complete schedule
    /// flushes this queue into components before processing weapon commands.
    pub pending: Vec<Projectile>,
}
impl Default for Launcher {
    fn default() -> Self {
        Self {
            next: 1,
            bombs: BTreeSet::new(),
            pending: Vec::new(),
        }
    }
}
#[derive(Component)]
pub struct ProjectileBody {
    pub state: Projectile,
    pub order: usize,
}
#[derive(Resource, Default)]
struct Spawned(Vec<Entity>);
pub struct Batch {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub requests: Vec<Request>,
    pub launcher: Launcher,
    pub randoms: Randoms,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
    pub launcher: Launcher,
    pub randoms: Randoms,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Launcher>()
        .init_resource::<Randoms>()
        .init_resource::<Spawned>()
        .init_schedule(WeaponStep)
        .add_systems(WeaponStep, process)
        .add_systems(
            AuthorityStep,
            (flush_pending, process)
                .chain()
                .in_set(super::Phase::Ranged),
        );
}
fn flush_pending(
    mut launcher: ResMut<Launcher>,
    existing: Query<&ProjectileBody>,
    mut commands: Commands,
) {
    let start = existing.iter().map(|p| p.order).max().map_or(0, |i| i + 1);
    for (order, state) in (start..).zip(std::mem::take(&mut launcher.pending)) {
        commands.spawn(ProjectileBody { state, order });
    }
}
type PlayerData = (
    &'static mut PhysicalBody,
    &'static Life,
    &'static CharacterValues,
    &'static mut Conditions,
    &'static mut Equipment,
    &'static Metabolism,
    &'static Controller,
    &'static mut Actions,
    &'static mut PlayerProjection,
    Option<&'static BodyPending>,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    identities: Res<'w, Identities>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    terrain: Res<'w, Terrain>,
    mining: Res<'w, crate::miner::Profiles>,
    throwing: Res<'w, crate::throwable::Profiles>,
    projectiles: Res<'w, crate::projectiles::Profiles>,
    launcher: ResMut<'w, Launcher>,
    randoms: ResMut<'w, Randoms>,
    events: ResMut<'w, Events>,
}
fn process(
    mut requests: ResMut<Requests>,
    mut context: Context,
    mut players: Query<PlayerData>,
    mut projectiles: Query<&mut ProjectileBody>,
    mut spawned: ResMut<Spawned>,
    mut commands: Commands,
) {
    *context.events = Events::default();
    spawned.0.clear();
    let mut shots = Vec::new();
    for request in std::mem::take(&mut requests.0) {
        let result = (|| -> Result<bool, String> {
            let entity = context
                .identities
                .players
                .get(&request.player)
                .ok_or("Weapon owner is missing")?;
            let (
                mut body,
                life,
                values,
                mut conditions,
                mut equipment,
                metabolism,
                controller,
                mut actions,
                mut projection,
                pending,
            ) = players
                .get_mut(*entity)
                .map_err(|_| "Weapon owner components are missing")?;
            let mut pawn = Pawn {
                id: request.player,
                body: &mut body.body,
                life,
                values,
                conditions: &mut conditions,
                equipment: &mut equipment,
                metabolism,
                controller,
                actions: &mut actions,
                pending: pending.is_some(),
            };
            let mut runtime = Runtime {
                frame: &context.frame,
                rules: &context.rules,
                terrain: &context.terrain,
                mining: &context.mining,
                throwing: &context.throwing,
                projectiles: &context.projectiles,
                launcher: &mut context.launcher,
                randoms: &mut context.randoms,
                events: &mut context.events,
                shots: &mut shots,
            };
            let consumed = match request.operation {
                Operation::Update => update(&mut pawn, &mut runtime)?,
                Operation::Cancel => {
                    cancel(&mut pawn, &mut runtime)?;
                    false
                }
            };
            projection.0.aim.clone_from(&pawn.actions.weapon.view);
            projection.0.ranged.clone_from(&pawn.actions.ranged);
            projection.0.poking = pawn.actions.miner.phase;
            projection.0.dig_time = pawn.actions.miner.visible_time(context.frame.game_time);
            projection.0.mining = pawn
                .actions
                .miner
                .cell
                .map(|p| (p, pawn.actions.miner.visible_progress()));
            Ok(consumed)
        })();
        let failed = result.is_err();
        context.events.results.push((request.player, result));
        if failed {
            break;
        }
    }
    if !shots.is_empty() {
        // Registration has no randomness or callbacks. Preserve its once-only
        // receipt for pre-existing objects as well as this transaction's shots.
        let Launcher { bombs, pending, .. } = &mut *context.launcher;
        for p in pending
            .iter_mut()
            .chain(projectiles.iter_mut().map(|p| &mut p.into_inner().state))
        {
            if crate::bomb::supported(p.value) && bombs.insert(p.id) {
                crate::bomb::register(p);
            }
        }
    }
    let start = projectiles
        .iter()
        .map(|p| p.order)
        .max()
        .map_or(context.launcher.pending.len(), |i| i + 1);
    for (order, state) in (start..).zip(shots) {
        spawned
            .0
            .push(commands.spawn(ProjectileBody { state, order }).id());
    }
}
struct Pawn<'a> {
    id: PlayerId,
    body: &'a mut crate::locomotion::Body,
    life: &'a Life,
    values: &'a CharacterValues,
    conditions: &'a mut Conditions,
    equipment: &'a mut Equipment,
    metabolism: &'a Metabolism,
    controller: &'a Controller,
    actions: &'a mut Actions,
    pending: bool,
}
struct Runtime<'a> {
    frame: &'a Frame,
    rules: &'a Rules,
    terrain: &'a Terrain,
    mining: &'a crate::miner::Profiles,
    throwing: &'a crate::throwable::Profiles,
    projectiles: &'a crate::projectiles::Profiles,
    launcher: &'a mut Launcher,
    randoms: &'a mut Randoms,
    events: &'a mut Events,
    shots: &'a mut Vec<Projectile>,
}
fn launch(
    shot: weapon_aim::Shot,
    bounds: (Vec3, Vec3),
    owner: PlayerId,
    runtime: &mut Runtime<'_>,
) -> bool {
    let Some(position) = weapon_aim::launch_position(
        shot.position,
        shot.velocity,
        runtime.projectiles.tip(shot.value),
        Some(bounds),
        |a, b| crate::raycast::segment(runtime.terrain, a, b).is_some(),
    ) else {
        return false;
    };
    let fire = shot.value & 1023 == 192 && (shot.value >> 14) & 15 == 4;
    let debris = crate::explosions::Debris {
        value: shot.value,
        position: position.to_array(),
        velocity: shot.velocity.to_array(),
        angular: shot.angular.to_array(),
        stop: u8::from(shot.disappear || fire),
        incendiary: fire,
        trail: fire.then_some(crate::explosions::Trail {
            size: 0.5,
            duration: f32::MAX,
        }),
    };
    let water =
        crate::fluids::is_water((runtime.terrain.value(position.floor().as_ivec3()) & 1023) as u16);
    let id = runtime.launcher.next;
    runtime.launcher.next += 1;
    let mut state = Projectile::create(id, debris, runtime.frame.age, Some(owner << 1), water);
    if crate::bomb::supported(state.value) && runtime.launcher.bombs.insert(id) {
        crate::bomb::register(&mut state);
    }
    runtime.shots.push(state);
    true
}
fn call(
    pawn: &mut Pawn<'_>,
    phase: Phase,
    direction: Vec3,
    runtime: &mut Runtime<'_>,
) -> Result<bool, String> {
    let Some((slot, value)) = pawn.actions.weapon.binding else {
        return Ok(false);
    };
    if pawn.pending {
        return Ok(false);
    }
    let c = weapon_aim::Context {
        value,
        phase,
        direction,
        time: runtime.frame.game_time,
        dt: runtime.frame.dt,
        eye: pawn.body.eye_with_yaw(pawn.values.yaw),
        right: Quat::from_rotation_y(pawn.values.yaw) * Vec3::X,
        up: Vec3::Y,
        velocity: Vec3::from_array(pawn.body.velocity),
        crouch: pawn.body.crouch,
        immersion: pawn.body.immersion_factor,
        strength: pawn
            .conditions
            .level_factors(
                pawn.values,
                pawn.equipment,
                pawn.metabolism,
                runtime.rules.mode,
            )
            .strength,
    };
    let bounds = pawn.body.bounds();
    let index = match value & 1023 {
        191 => 0,
        200 => 1,
        _ => 2,
    };
    let throwing = runtime.throwing.supported(value);
    let had_throw_random = runtime.randoms.throwing.is_some();
    let mut random = if throwing {
        runtime
            .randoms
            .throwing
            .take()
            .unwrap_or_else(|| Random::new(runtime.rules.seed ^ 0x54485257))
    } else {
        std::mem::replace(&mut runtime.randoms.weapons[index], Random::new(0))
    };
    let before = random.state();
    let throw_profiles = runtime.throwing;
    let count = pawn.equipment.inventory.slot(slot).count;
    let Actions { weapon, ranged, .. } = &mut *pawn.actions;
    let mut fire = |shot| {
        if launch(shot, bounds, pawn.id, runtime) {
            ranged.get_or_insert_default().attacks += 1;
            true
        } else {
            false
        }
    };
    let out = if throwing {
        throw_profiles.step(
            &mut weapon.state,
            &mut random,
            &c,
            crate::throwable::Thrower {
                count,
                inventory: true,
                player: true,
            },
            &mut fire,
        )
    } else {
        weapon.state.step(&mut random, &c, &mut fire)
    };
    if throwing {
        if had_throw_random || before != random.state() {
            runtime.randoms.throwing = Some(random);
            runtime.events.save_requested = true;
        }
    } else {
        runtime.randoms.weapons[index] = random;
    }
    if out.remove > 0 {
        pawn.equipment.inventory.remove_slot(slot, out.remove);
        runtime.events.save_requested = true;
    }
    if out.poke {
        pawn.actions.miner.poke(false);
    }
    if out.value != value {
        pawn.equipment.inventory.remove_slot(slot, 1);
        if !pawn.equipment.inventory.add_slot(slot, out.value, 1) {
            return Err("Cannot replace active weapon value".into());
        }
    }
    if let Some(wear) = out.wear
        && !pawn.equipment.inventory.creative
    {
        crate::item_damage::active(&mut pawn.equipment.inventory, slot, wear);
    }
    let current = pawn.equipment.inventory.slot(slot);
    pawn.actions.weapon.binding = (current.count > 0).then_some((slot, current.value));
    pawn.actions.weapon.view = out
        .sights
        .zip(out.first)
        .zip(pawn.actions.weapon.state.pose)
        .map(|((direction, (offset, rotation)), pose)| weapon_aim::View {
            slot: slot as u8,
            direction: direction.to_array(),
            offset: offset.to_array(),
            rotation: rotation.to_array(),
            hand: pose.hand,
            hand_offset: pose.offset.to_array(),
            hand_rotation: pose.rotation.to_array(),
        });
    for cue in out.sounds {
        runtime.events.effects.push(Effect::Sound {
            player: pawn.id,
            cue,
            eye: c.eye,
        });
    }
    if let Some(notice) = out.notice {
        runtime.events.effects.push(Effect::Notice {
            player: pawn.id,
            notice,
        });
    }
    pawn.body.total_impulse = (Vec3::from_array(pawn.body.total_impulse) + out.impulse).to_array();
    if let Some((position, loudness, range)) = out.noise {
        runtime.events.effects.push(Effect::Noise {
            position,
            loudness,
            range,
        });
    }
    if let Some((position, direction)) = out.smoke {
        runtime.events.effects.push(Effect::Smoke {
            player: pawn.id,
            position,
            direction,
        });
    }
    if out.value != value || out.wear.is_some() || matches!(phase, Phase::Completed) {
        runtime.events.save_requested = true;
    }
    Ok(out.abort)
}
fn cancel(pawn: &mut Pawn<'_>, runtime: &mut Runtime<'_>) -> Result<(), String> {
    if let Some((slot, value)) = pawn.actions.weapon.binding
        && pawn.equipment.inventory.slot(slot).value == value
        && pawn.equipment.inventory.slot(slot).count > 0
    {
        call(
            pawn,
            Phase::Cancelled,
            pawn.actions.weapon.direction,
            runtime,
        )?;
    }
    pawn.actions.weapon.binding = None;
    pawn.actions.weapon.view = None;
    pawn.actions.weapon.state = State::default();
    pawn.actions.weapon.blocked = true;
    Ok(())
}
fn update(pawn: &mut Pawn<'_>, runtime: &mut Runtime<'_>) -> Result<bool, String> {
    let aim = pawn.controller.input.aim;
    let held = aim || pawn.controller.input.aim_started;
    if !pawn.controller.input.active
        || pawn.controller.input.cancel_aim
        || pawn.conditions.sleep_blocked()
        || pawn.life.health <= 0.
        || runtime
            .frame
            .tick
            .saturating_sub(pawn.controller.last_input)
            > 15
        || pawn.actions.open_bench.is_some()
        || pawn.actions.inspecting_stats
    {
        cancel(pawn, runtime)?;
        return Ok(false);
    }
    if let Some((slot, value)) = pawn.actions.weapon.binding
        && (slot != usize::from(pawn.values.selected)
            || pawn.equipment.inventory.slot(slot).count == 0
            || pawn.equipment.inventory.slot(slot).value != value)
    {
        cancel(pawn, runtime)?;
    }
    if !held {
        let active = pawn.actions.weapon.binding.is_some();
        if active {
            call(
                pawn,
                Phase::Completed,
                pawn.actions.weapon.direction,
                runtime,
            )?;
            pawn.actions.weapon.last_action = runtime.frame.game_time;
            pawn.actions.weapon.binding = None;
            pawn.actions.weapon.state = State::default();
        }
        pawn.actions.weapon.view = None;
        pawn.actions.weapon.blocked = false;
        return Ok(active);
    }
    if pawn.actions.weapon.blocked {
        return Ok(false);
    }
    let Some(item) = pawn
        .equipment
        .inventory
        .item(usize::from(pawn.values.selected))
        .filter(|v| weapon_aim::supported(*v, runtime.throwing))
    else {
        return Ok(false);
    };
    let wait = if runtime.rules.survival {
        1.4f32
    } else {
        0.1f32
    };
    if runtime.frame.game_time - pawn.actions.weapon.last_action <= f64::from(wait) {
        return Ok(false);
    }
    if !runtime.mining.sufficient(
        (item & 1023) as u16,
        pawn.values.level,
        !runtime.rules.survival,
        runtime.rules.mechanics,
    ) {
        let level = runtime
            .mining
            .all()
            .get(&((item & 1023) as u16))
            .map_or(1, |p| p.level);
        runtime.events.effects.push(Effect::Notice {
            player: pawn.id,
            notice: weapon_aim::Notice::RequiresLevel { item, level },
        });
        pawn.actions.miner.poke(false);
        pawn.actions.weapon.blocked = true;
        return Ok(true);
    }
    pawn.actions.weapon.binding = Some((usize::from(pawn.values.selected), item));
    let direction =
        Quat::from_euler(EulerRot::YXZ, pawn.values.yaw, pawn.values.pitch, 0.) * Vec3::NEG_Z;
    pawn.actions.weapon.direction = direction;
    if call(pawn, Phase::InProgress, direction, runtime)? {
        let (last, random) = pawn
            .conditions
            .vital_sounds
            .get_or_insert_with(|| (-1000., Random::new(pawn.id as u32)));
        if runtime.frame.age > *last + 1. {
            *last = runtime.frame.age;
            runtime.events.effects.push(Effect::Moan {
                position: pawn.body.eye_with_yaw(pawn.values.yaw),
                pitch: -0.1 + 0.2 * random.unit(),
            });
        }
        cancel(pawn, runtime)?;
    } else if !aim {
        call(pawn, Phase::Completed, direction, runtime)?;
        pawn.actions.weapon.last_action = runtime.frame.game_time;
        pawn.actions.weapon.binding = None;
        pawn.actions.weapon.state = State::default();
        pawn.actions.weapon.view = None;
    }
    pawn.actions.miner.cell = None;
    Ok(true)
}
impl AuthorityWorld {
    pub fn weapons(
        &mut self,
        rules: Rules,
        frame: Frame,
        batch: Batch,
        terrain: &mut Terrain,
    ) -> Result<Output, String> {
        let mut ids = Vec::with_capacity(batch.players.len());
        for actor in batch.players.into_values() {
            let id = actor.view.id;
            let cold = actor.body.is_none();
            spawn_player(&mut self.world, actor, true)?;
            ids.push((id, cold));
        }
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        self.world.insert_resource(batch.launcher);
        self.world.insert_resource(batch.randoms);
        self.world.resource_mut::<Requests>().0 = batch.requests;
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        self.world.run_schedule(WeaponStep);
        std::mem::swap(terrain, &mut self.world.resource_mut::<Terrain>());
        let mut launcher = std::mem::take(&mut *self.world.resource_mut::<Launcher>());
        for entity in std::mem::take(&mut self.world.resource_mut::<Spawned>().0) {
            let p = self
                .world
                .get_entity_mut(entity)
                .map_err(|_| "Weapon projectile entity is missing")?
                .take::<ProjectileBody>()
                .ok_or("Weapon projectile component is missing")?;
            launcher.pending.push(p.state);
            self.world.despawn(entity);
        }
        let mut players = BTreeMap::new();
        for (id, cold) in ids {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold {
                actor.body = None;
            }
            players.insert(id, actor);
        }
        Ok(Output {
            players,
            launcher,
            randoms: std::mem::take(&mut *self.world.resource_mut::<Randoms>()),
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "weapons_tests.rs"]
mod tests;
