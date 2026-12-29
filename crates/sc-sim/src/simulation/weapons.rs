//! Canonical weapon sessions, ordered aim kernels and projectile creation.
//! Terrain obstruction is resolved inside the same source-state transaction.
use super::{entities::*, *};
use sc_core::noise::Random;
use sc_world::{
    projectiles::Projectile,
    protocol::ServerMessage,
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
        directory: &'static str,
        position: Vec3,
        pitch: f32,
        minimum: f32,
    },
    Salvage {
        value: u32,
        position: [f32; 3],
        velocity: [f32; 3],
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
pub struct Batch {
    pub players: players::Input,
    pub requests: Vec<Request>,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<Launcher>()
        .init_resource::<Randoms>()
        .init_schedule(WeaponStep)
        .add_systems(WeaponStep, process);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (flush_pending, process)
            .chain()
            .in_set(FixturePhase::Ranged),
    );
}
#[cfg(test)]
fn flush_pending(
    mut launcher: ResMut<Launcher>,
    existing: Query<&ProjectileBody>,
    mut commands: Commands,
    mut registry: ResMut<super::flight::Registry>,
) {
    let start = existing.iter().map(|p| p.order).max().map_or(0, |i| i + 1);
    for (order, state) in (start..).zip(std::mem::take(&mut launcher.pending)) {
        let entity = commands.spawn(ProjectileBody { state, order }).id();
        registry.insert(entity, order);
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
    Has<villagers::InfiniteAmmo>,
    Has<villagers::UnbreakableTools>,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Context<'w> {
    identities: Res<'w, Identities>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    terrain: Res<'w, Terrain>,
    mining: Res<'w, sc_world::miner::Profiles>,
    item_damage: Res<'w, sc_world::item_damage::Profiles>,
    throwing: Res<'w, sc_world::throwable::Profiles>,
    projectiles: Res<'w, sc_world::projectiles::Profiles>,
    launcher: ResMut<'w, Launcher>,
    registry: ResMut<'w, super::flight::Registry>,
    randoms: ResMut<'w, Randoms>,
    events: ResMut<'w, Events>,
}
fn process(
    mut requests: ResMut<Requests>,
    mut context: Context,
    mut players: Query<PlayerData>,
    mut projectiles: Query<&mut ProjectileBody>,
    mut commands: Commands,
) {
    *context.events = Events::default();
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
                infinite_ammo,
                unbreakable,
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
                infinite_ammo,
                unbreakable,
            };
            let mut runtime = Runtime {
                frame: &context.frame,
                rules: &context.rules,
                terrain: &context.terrain,
                mining: &context.mining,
                item_damage: &context.item_damage,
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
            projection.0.scope = pawn.actions.weapon.scope;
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
            if sc_world::fireworks::is_timed(p.value) && bombs.insert(p.id) {
                sc_world::fireworks::register_timed(p);
            }
        }
    }
    let start = projectiles
        .iter()
        .map(|p| p.order)
        .max()
        .map_or(context.launcher.pending.len(), |i| i + 1);
    for (order, state) in (start..).zip(shots) {
        let entity = commands.spawn(ProjectileBody { state, order }).id();
        context.registry.insert(entity, order);
    }
}
struct Pawn<'a> {
    id: PlayerId,
    body: &'a mut sc_world::locomotion::Body,
    life: &'a Life,
    values: &'a CharacterValues,
    conditions: &'a mut Conditions,
    equipment: &'a mut Equipment,
    metabolism: &'a Metabolism,
    controller: &'a Controller,
    actions: &'a mut Actions,
    pending: bool,
    infinite_ammo: bool,
    unbreakable: bool,
}
struct Runtime<'a> {
    frame: &'a Frame,
    rules: &'a Rules,
    terrain: &'a Terrain,
    mining: &'a sc_world::miner::Profiles,
    item_damage: &'a sc_world::item_damage::Profiles,
    throwing: &'a sc_world::throwable::Profiles,
    projectiles: &'a sc_world::projectiles::Profiles,
    launcher: &'a mut Launcher,
    randoms: &'a mut Randoms,
    events: &'a mut Events,
    shots: &'a mut Vec<Projectile>,
}
struct Launch<'a> {
    infinite_ammo: bool,
    frame: &'a Frame,
    terrain: &'a Terrain,
    projectiles: &'a sc_world::projectiles::Profiles,
    launcher: &'a mut Launcher,
    shots: &'a mut Vec<Projectile>,
}
fn launch(
    shot: weapon_aim::Shot,
    bounds: (Vec3, Vec3),
    owner: PlayerId,
    runtime: &mut Launch<'_>,
) -> bool {
    let Some(position) = weapon_aim::launch_position(
        shot.position,
        shot.velocity,
        runtime.projectiles.tip(shot.value),
        Some(bounds),
        |a, b| sc_world::raycast::segment(runtime.terrain, a, b).is_some(),
    ) else {
        return false;
    };
    let fire = shot.value & 1023 == 192 && (shot.value >> 14) & 15 == 4;
    let debris = sc_world::explosions::Debris {
        value: shot.value,
        position: position.to_array(),
        velocity: shot.velocity.to_array(),
        angular: shot.angular.to_array(),
        stop: u8::from(shot.disappear || fire || (runtime.infinite_ammo && shot.value & 1023 == 192)),
        incendiary: fire,
        trail: fire.then_some(sc_world::explosions::Trail {
            size: 0.5,
            duration: f32::MAX,
        }),
    };
    let water =
        sc_world::fluids::is_water((runtime.terrain.value(position.floor().as_ivec3()) & 1023) as u16);
    let id = runtime.launcher.next;
    runtime.launcher.next += 1;
    let mut state = Projectile::create(id, debris, runtime.frame.age, Some(owner << 1), water);
    if sc_world::fireworks::is_timed(state.value) && runtime.launcher.bombs.insert(id) {
        sc_world::fireworks::register_timed(&mut state);
    }
    runtime.shots.push(state);
    true
}
fn apply_output(
    pawn: &mut Pawn<'_>,
    slot: usize,
    value: u32,
    eye: Vec3,
    completed: bool,
    mut out: weapon_aim::Output,
    runtime: &mut Runtime<'_>,
) -> Result<bool, String> {
    // Preserve the load, never the draw or cocked hammer.
    if pawn.infinite_ammo && completed {
        let ammo = match value & 1023 {
            191 | 200 => 0xf0,
            212 => 0x3b,
            _ => 0,
        };
        out.value |= value & (ammo << 14);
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
        && !pawn.unbreakable
        && !pawn.equipment.inventory.creative
        && let Some((value, position, velocity)) = items::damage_selected_with_salvage(
            &mut pawn.equipment.inventory,
            slot,
            wear,
            runtime.item_damage,
            runtime.rules.seed,
            runtime.frame.tick,
            pawn.id,
            pawn.body,
            pawn.values.yaw,
        )
    {
        runtime.events.effects.push(Effect::Salvage {
            value,
            position,
            velocity,
        });
    }
    for cue in out.sounds {
        runtime.events.effects.push(Effect::Sound {
            player: pawn.id,
            cue,
            eye,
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
    if out.value != value || out.wear.is_some() || completed {
        runtime.events.save_requested = true;
    }
    Ok(out.abort)
}
fn weapon_context(pawn: &Pawn<'_>, value: u32, phase: Phase, direction: Vec3, runtime: &Runtime<'_>) -> weapon_aim::Context {
    weapon_aim::Context {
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
    }
}
fn make_fire_closure<'a>(
    bounds: (Vec3, Vec3),
    player: PlayerId,
    tick: u64,
    ranged: &'a mut Option<weapon_aim::Statistics>,
    launch_context: &'a mut Launch<'_>,
    effects: &'a mut Vec<Effect>,
) -> impl FnMut(weapon_aim::Shot) -> bool + 'a {
    move |shot: weapon_aim::Shot| {
        let shot_value = shot.value;
        let shot_pos = shot.position;
        if launch(shot, bounds, player, launch_context) {
            if sc_world::fireworks::supported(shot_value) {
                let pitch = -0.2
                    + 0.4 * ((tick.wrapping_mul(2654435761) & 1023) as f32 / 1023.);
                effects.push(Effect::Moan {
                    directory: "Audio/FireworksWhoosh",
                    position: shot_pos,
                    pitch,
                    minimum: 8.,
                });
                effects.push(Effect::Noise {
                    position: shot_pos,
                    loudness: 1.,
                    range: 10.,
                });
            }
            ranged.get_or_insert_default().attacks += 1;
            true
        } else {
            false
        }
    }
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
    let c = weapon_context(pawn, value, phase, direction, runtime);
    let bounds = pawn.body.bounds();
    let index = match value & 1023 {
        191 => 0,
        200 => 1,
        _ => 2,
    };
    let throwing = runtime.throwing.supported(value);
    let had_throw_random = runtime.randoms.throwing.is_some();
    let random = if throwing {
        runtime
            .randoms
            .throwing
            .get_or_insert_with(|| Random::new(runtime.rules.seed ^ 0x54485257))
    } else {
        &mut runtime.randoms.weapons[index]
    };
    let before = random.state();
    let out = {
        let mut launch_context = Launch {
            infinite_ammo: pawn.infinite_ammo,
            frame: runtime.frame,
            terrain: runtime.terrain,
            projectiles: runtime.projectiles,
            launcher: runtime.launcher,
            shots: runtime.shots,
        };
        let throw_profiles = runtime.throwing;
        let count = pawn.equipment.inventory.slot(slot).count;
        let Actions { weapon, ranged, .. } = &mut *pawn.actions;
        let mut fire = make_fire_closure(
            bounds,
            pawn.id,
            runtime.frame.tick,
            ranged,
            &mut launch_context,
            &mut runtime.events.effects,
        );
        if throwing {
            throw_profiles.step(
                &mut weapon.state,
                random,
                &c,
                sc_world::throwable::Thrower {
                    count,
                    inventory: true,
                    player: true,
                },
                &mut fire,
            )
        } else {
            weapon.state.step(random, &c, &mut fire)
        }
    };
    if throwing {
        if had_throw_random || before != random.state() {
            runtime.events.save_requested = true;
        } else {
            runtime.randoms.throwing = None;
        }
    }
    let sights = out.sights;
    let first = out.first;
    let abort = apply_output(
        pawn,
        slot,
        value,
        c.eye,
        matches!(phase, Phase::Completed),
        out,
        runtime,
    )?;
    let current = pawn.equipment.inventory.slot(slot);
    pawn.actions.weapon.binding = (current.count > 0).then_some((slot, current.value));
    pawn.actions.weapon.view = sights
        .zip(first)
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
    Ok(abort)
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
    pawn.actions.weapon.clear_zoom();
    pawn.actions.weapon.state = State::default();
    pawn.actions.weapon.blocked = true;
    Ok(())
}
fn require_weapon_level(pawn: &mut Pawn<'_>, item: u32, runtime: &mut Runtime<'_>) -> bool {
    if runtime.mining.sufficient(
        (item & 1023) as u16,
        pawn.values.level,
        !runtime.rules.survival,
        runtime.rules.mechanics,
    ) {
        return true;
    }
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
    false
}
fn update_scoped(
    pawn: &mut Pawn<'_>,
    slot: usize,
    item: u32,
    runtime: &mut Runtime<'_>,
) -> Result<bool, String> {
    if pawn.actions.weapon.binding.is_some() {
        cancel(pawn, runtime)?;
    }
    let selected = slot as u8;
    if pawn.actions.weapon.zoom_level > 0 && pawn.actions.weapon.zoom_slot != selected {
        pawn.actions.weapon.clear_zoom();
    }
    let eye = pawn.body.eye_with_yaw(pawn.values.yaw);
    let factors = pawn.conditions.level_factors(
        pawn.values,
        pawn.equipment,
        pawn.metabolism,
        runtime.rules.mode,
    );
    let walk = if pawn.body.profile.walk > 0. {
        pawn.body.profile.walk
    } else {
        4.5
    } * factors.speed;
    let horiz_speed = Vec2::new(pawn.body.velocity[0], pawn.body.velocity[2]).length();
    let standing = pawn.body.standing.is_some() || pawn.values.flying;
    let zoom_steps = pawn.controller.input.zoom_steps % 3;
    let fire_weapon = pawn.controller.input.fire_weapon;
    if zoom_steps > 0 {
        if !require_weapon_level(pawn, item, runtime) {
            pawn.actions.weapon.clear_zoom();
            return Ok(true);
        }
        let next = (pawn.actions.weapon.zoom_level + zoom_steps) % 3;
        if next != pawn.actions.weapon.zoom_level {
            pawn.actions.weapon.zoom_level = next;
            pawn.actions.weapon.zoom_slot = selected;
            pawn.actions.weapon.zoom_since = runtime.frame.game_time;
            let (name, pitch) = match next {
                1 => ("Audio/HammerCock", 0.15),
                2 => ("Audio/HammerCock", 0.30),
                _ => ("Audio/HammerUncock", 0.15),
            };
            runtime.events.effects.push(Effect::Sound {
                player: pawn.id,
                cue: weapon_aim::Sound {
                    name,
                    volume: 1.,
                    pitch,
                    position: Some(eye),
                    minimum: 4.,
                    delay: None,
                },
                eye,
            });
        }
    }
    if fire_weapon {
        let wait = if runtime.rules.survival {
            1.4f32
        } else {
            0.1f32
        };
        if pawn.actions.weapon.last_action <= 0.
            || runtime.frame.game_time - pawn.actions.weapon.last_action > f64::from(wait)
        {
            if !require_weapon_level(pawn, item, runtime) {
                pawn.actions.weapon.clear_zoom();
                return Ok(true);
            }
            if !pawn.pending {
                let elapsed = (runtime.frame.game_time - pawn.actions.weapon.zoom_since) as f32;
                let (aim_spread, _) = weapon_aim::scope_inaccuracy(
                    pawn.actions.weapon.zoom_level,
                    elapsed,
                    horiz_speed,
                    walk,
                    standing,
                    pawn.body.crouch,
                );
                let direction = Quat::from_euler(
                    EulerRot::YXZ,
                    pawn.values.yaw,
                    pawn.values.pitch,
                    0.,
                ) * Vec3::NEG_Z;
                let c = weapon_context(pawn, item, Phase::Completed, direction, runtime);
                let bounds = pawn.body.bounds();
                let mut launch_context = Launch {
                    infinite_ammo: pawn.infinite_ammo,
                    frame: runtime.frame,
                    terrain: runtime.terrain,
                    projectiles: runtime.projectiles,
                    launcher: runtime.launcher,
                    shots: runtime.shots,
                };
                let consume_scope = !pawn.unbreakable && !pawn.equipment.inventory.creative;
                let out = {
                    let ranged = &mut pawn.actions.ranged;
                    let mut fire = make_fire_closure(
                        bounds,
                        pawn.id,
                        runtime.frame.tick,
                        ranged,
                        &mut launch_context,
                        &mut runtime.events.effects,
                    );
                    weapon_aim::fire_scoped_musket(
                        &mut runtime.randoms.weapons[2],
                        &c,
                        pawn.actions.weapon.zoom_level,
                        aim_spread,
                        consume_scope,
                        &mut fire,
                    )
                };
                apply_output(pawn, slot, item, c.eye, true, out, runtime)?;
                pawn.actions.weapon.last_action = runtime.frame.game_time;
                pawn.actions.weapon.clear_zoom();
                pawn.actions.miner.cell = None;
                return Ok(true);
            }
        }
    }
    if pawn.actions.weapon.zoom_level > 0 {
        let elapsed = (runtime.frame.game_time - pawn.actions.weapon.zoom_since) as f32;
        let (_, blur) = weapon_aim::scope_inaccuracy(
            pawn.actions.weapon.zoom_level,
            elapsed,
            horiz_speed,
            walk,
            standing,
            pawn.body.crouch,
        );
        pawn.actions.weapon.scope = Some(weapon_aim::ScopeView {
            slot: selected,
            level: pawn.actions.weapon.zoom_level,
            blur,
        });
    } else {
        pawn.actions.weapon.scope = None;
    }
    Ok(zoom_steps > 0 || fire_weapon)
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
            > sc_world::protocol::INPUT_HOLD_TICKS
        || pawn.actions.open_bench.is_some()
        || pawn.actions.inspecting_stats
    {
        cancel(pawn, runtime)?;
        return Ok(false);
    }
    let selected = usize::from(pawn.values.selected);
    let selected_item = pawn.equipment.inventory.item(selected);
    if let Some(item) = selected_item.filter(|v| sc_world::plugin_items::has_attachment(*v)) {
        return update_scoped(pawn, selected, item, runtime);
    }
    if pawn.actions.weapon.zoom_level > 0 {
        pawn.actions.weapon.clear_zoom();
    }
    if let Some((slot, value)) = pawn.actions.weapon.binding
        && (slot != selected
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
    let Some(item) = selected_item.filter(|v| weapon_aim::supported(*v, runtime.throwing)) else {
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
    if !require_weapon_level(pawn, item, runtime) {
        return Ok(true);
    }
    pawn.actions.weapon.binding = Some((selected, item));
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
                directory: sc_world::player_profile::voice(pawn.values.female).moan,
                position: pawn.body.eye_with_yaw(pawn.values.yaw),
                pitch: -0.1 + 0.2 * random.unit(),
                minimum: 4.,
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
fn run_schedule(world: &mut World, requests: Vec<Request>) -> Events {
    world.resource_mut::<Requests>().0 = requests;
    world.run_schedule(WeaponStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

pub(super) fn run_action(world: &mut World, request: Request) -> Result<bool, String> {
    let player = request.player;
    let mut events = run_schedule(world, vec![request]);
    world
        .resource_mut::<SaveRequest>()
        .record(events.save_requested);
    if events.results.len() != 1 {
        return Err("Weapon action result count is invalid".into());
    }
    let (owner, consumed) = events
        .results
        .pop()
        .ok_or("Weapon action result is missing")?;
    if owner != player {
        return Err("Weapon action result has another owner".into());
    }
    let consumed = consumed?;
    for effect in events.effects {
        publish_effect(world, effect)?;
    }
    Ok(consumed)
}

pub(super) fn cancel_resident(world: &mut World, player: PlayerId) -> Result<(), String> {
    if !world.resource::<Identities>().players.contains_key(&player) {
        return Ok(());
    }
    run_action(
        world,
        Request {
            player,
            operation: Operation::Cancel,
        },
    )
    .map(|_| ())
}

fn publish_effect(world: &mut World, effect: Effect) -> Result<(), String> {
    match effect {
        Effect::Sound { player, cue, eye } => {
            let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
            let seed = world.resource::<Rules>().seed;
            let mut sound = effects::material_state(world, seed).fixed(
                cue.name.into(),
                cue.volume,
                cue.pitch,
                cue.position.unwrap_or(eye),
                cue.minimum,
                clock,
            );
            if let Some(delay) = cue.delay {
                sound.at += f64::from(delay);
            }
            if cue.position.is_none() {
                world
                    .resource_mut::<effects::Outbox>()
                    .0
                    .push((player, ServerMessage::MaterialSound(sound)));
            } else {
                effects::publish_material(world, sound, cue.delay.is_none())?;
            }
        }
        Effect::Notice { player, notice } => world
            .resource_mut::<effects::Outbox>()
            .0
            .push((player, ServerMessage::WeaponNotice(notice))),
        Effect::Noise {
            position,
            loudness,
            range,
        } => {
            if loudness >= 0.25 {
                reactions::publish_resident(
                    world,
                    reactions::Operation::Noise {
                        source: None,
                        position,
                        loudness,
                        range,
                    },
                )?;
            }
        }
        Effect::Smoke {
            player,
            position,
            direction,
        } => {
            let serial = world.resource_mut::<effects::VisualSequence>().allocate();
            let seed = world.resource::<Frame>().tick as u32 ^ player as u32;
            effects::publish_blast(
                world,
                sc_world::blast::Effect::GunSmoke {
                    serial,
                    position: position.to_array(),
                    direction: direction.to_array(),
                    seed,
                },
            )?;
        }
        Effect::Moan {
            directory,
            position,
            pitch,
            minimum,
        } => effects::publish_blast(
            world,
            sc_world::blast::Effect::Sound {
                directory: directory.into(),
                pitch,
                position: position.to_array(),
                minimum,
            },
        )?,
        Effect::Salvage {
            value,
            position,
            velocity,
        } => {
            let age = world.resource::<Frame>().age;
            items::spawn_pickable(world, value, 1, position, Some(velocity), None, age);
            effects::publish_pickables(world)?;
        }
    }
    Ok(())
}

impl AuthorityWorld {
    pub fn cancel_weapon(&mut self, rules: Rules, player: PlayerId) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        cancel_resident(&mut self.world, player)
    }
    pub fn weapon_randoms(&self) -> &Randoms {
        self.world.resource::<Randoms>()
    }
    pub fn seed_weapon_randoms(&mut self, seed: u32) {
        *self.world.resource_mut::<Randoms>() = Randoms {
            weapons: std::array::from_fn(|i| Random::new(seed ^ (0x57455000 + i as u32))),
            throwing: None,
        };
    }
    pub fn restore_throw_random(&mut self, throwing: Option<Random>) {
        self.world.resource_mut::<Randoms>().throwing = throwing;
    }
    pub fn weapons(&mut self, rules: Rules, frame: Frame, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        self.world.insert_resource(rules);
        self.world.insert_resource(frame);
        run_schedule(&mut self.world, batch.requests);
        let players = self.finish_players(cohort, true)?;
        Ok(Output { players })
    }
}

#[cfg(test)]
#[path = "weapons_tests.rs"]
mod tests;
