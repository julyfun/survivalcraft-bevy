//! Interaction admission and inventory changes on the canonical player components.
use super::{entities::*, *};
use sc_world::{
    electric_parameter::{Kind, Parameter},
    protocol::{ActionRay, ServerMessage},
    raycast::{self, Mode},
    terrain::{RayHit, key},
};

struct Context {
    pub player: PlayerId,
    pub held: Option<u32>,
    pub eye: Vec3,
    pub direction: Vec3,
    pub touch: bool,
    pub attack: bool,
    pub dig: bool,
    pub dig_blocked: bool,
    pub target: Option<sc_world::protocol::Target>,
    dig_target: Option<DigAnchor>,
}

pub struct ParameterEdit<'a> {
    pub player: PlayerId,
    pub target: &'a sc_world::protocol::Target,
    pub parameter: Parameter,
}

pub enum Edit {
    ClearMining,
    ClearMiner,
    TrackDig(sc_world::protocol::Target),
    OpenBench([i32; 3]),
    RemoveSelected(u32),
    DamageSelected,
    ReplaceSelected { expected: u32, value: u32 },
}
struct Bucket {
    pub player: PlayerId,
    pub item: u32,
    pub gather: Option<sc_world::terrain::RayHit>,
    pub interaction: Option<sc_world::terrain::RayHit>,
    pub body_gather: bool,
    pub body_interaction: bool,
}
type PlayerData = (
    &'static mut Actions,
    &'static Controller,
    &'static Equipment,
    &'static CharacterValues,
    &'static Life,
    &'static mut PlayerProjection,
);
pub(crate) fn eye_forward(yaw: f32, pitch: f32) -> Vec3 {
    Quat::from_euler(bevy::math::EulerRot::YXZ, yaw, pitch, 0.) * Vec3::NEG_Z
}

fn prepare(
    In((id, survival)): In<(PlayerId, bool)>,
    identities: Res<Identities>,
    clock: Res<timeflow::WorldTime>,
    mut players: Query<PlayerData>,
) -> Result<Option<Context>, String> {
    let entity = *identities
        .players
        .get(&id)
        .ok_or("Interaction player is missing")?;
    let (mut actions, controller, equipment, values, life, mut projection) = players
        .get_mut(entity)
        .map_err(|_| "Interaction components are missing")?;
    let held = equipment.inventory.item(usize::from(values.selected));
    let input = &controller.input;
    let center = matches!(input.action_ray, ActionRay::Center(_));
    let weapon = held.is_some_and(|value| {
        sc_world::plugin_items::has_attachment(value) || sc_world::slash::machete(value)
    });
    let attack = input.fire_weapon && held.is_some() && !weapon;
    let dig = input.dig && !attack && (center || !weapon);
    let legacy_attack = dig && !center && (survival || input.action_ray.is_touch());
    if !dig || life.health <= 0. {
        actions.dig_target = None;
    }
    if actions.weapon.last_action > 0.
        && clock.calendar.game_time - actions.weapon.last_action <= 0.33000001311302185
    {
        actions.miner.cell = None;
        projection.0.mining = None;
        return Ok(None);
    }
    if !legacy_attack
        && let Some(combat) = actions.combat.as_mut()
    {
        combat.dig_blocked = false;
    }
    if life.health <= 0. || (!dig && !input.use_item && !attack) {
        projection.0.mining = None;
        return Ok(None);
    }
    if attack {
        actions.miner.cell = None;
        actions.miner.poke(false);
    }
    Ok(Some(Context {
        player: id,
        held,
        eye: Vec3::from_array(projection.0.position),
        direction: controller.input.action_ray.direction()
            .unwrap_or_else(|| eye_forward(values.yaw, values.pitch)),
        touch: input.action_ray.is_touch(),
        attack: attack || legacy_attack,
        dig,
        dig_blocked: actions.combat.as_ref().is_some_and(|c| c.dig_blocked),
        target: controller.input.target.clone(),
        dig_target: actions.dig_target.clone(),
    }))
}
pub(super) fn edit(
    In((id, edit)): In<(PlayerId, Edit)>,
    identities: Res<Identities>,
    rules: Res<Rules>,
    frame: Res<Frame>,
    item_damage: Res<sc_world::item_damage::Profiles>,
    mut pool: ResMut<items::Pool>,
    mut players: Query<ToolUser>,
) -> Result<bool, String> {
    let entity = *identities
        .players
        .get(&id)
        .ok_or("Interaction player is missing")?;
    let (mut actions, mut equipment, values, body, mut projection, unbreakable) = players
        .get_mut(entity)
        .map_err(|_| "Interaction components are missing")?;
    let slot = usize::from(values.selected);
    Ok(match edit {
        Edit::ClearMining => {
            projection.0.mining = None;
            true
        }
        Edit::ClearMiner => {
            actions.miner.cell = None;
            true
        }
        Edit::TrackDig(target) => {
            actions.dig_target = Some(DigAnchor {
                target,
                broken: false,
            });
            true
        }
        Edit::OpenBench(cell) => {
            actions.open_bench = Some(cell);
            true
        }
        Edit::RemoveSelected(count) => equipment.inventory.remove_slot(slot, count) > 0,
        Edit::DamageSelected if unbreakable => true,
        Edit::DamageSelected => {
            if let Some((value, position, velocity)) = items::damage_selected_with_salvage(
                &mut equipment.inventory,
                slot,
                1,
                &item_damage,
                rules.seed,
                frame.tick,
                id,
                &body.body,
                values.yaw,
            ) {
                pool.0
                    .add(value, 1, position, Some(velocity), None, frame.age);
            }
            true
        }
        Edit::ReplaceSelected { expected, value } => {
            sc_world::bucket::replace_active(&mut equipment.inventory, slot, expected, value)
        }
    })
}
fn bucket(
    In(request): In<Bucket>,
    identities: Res<Identities>,
    mut terrain: ResMut<Terrain>,
    catalog: Res<Catalog>,
    mut spread: ResMut<items::SpreadState>,
    mut players: Query<(&mut Equipment, &CharacterValues)>,
) -> Result<sc_world::bucket::Outcome, String> {
    let entity = *identities
        .players
        .get(&request.player)
        .ok_or("Bucket player is missing")?;
    let (mut equipment, values) = players
        .get_mut(entity)
        .map_err(|_| "Bucket components are missing")?;
    Ok(sc_world::bucket::apply(
        &mut terrain,
        &catalog,
        &mut spread.0,
        &mut equipment.inventory,
        sc_world::bucket::Request {
            slot: usize::from(values.selected),
            item: request.item,
            gather: request.gather.as_ref(),
            interaction: request.interaction.as_ref(),
            body_gather: request.body_gather,
            body_interaction: request.body_interaction,
        },
    ))
}
pub struct BlockUse {
    hit: RayHit,
    eye: Vec3,
    held: Option<u32>,
    direction: Vec3,
}

pub struct Cursor {
    context: Context,
    reach: f32,
    nearest: Option<(BodyId, f32)>,
}

pub enum Resolution {
    Done,
    Whistle(Vec3),
    Melee(melee::Request),
    Mine(RayHit),
    Saddle(BodyId),
    Milk {
        target: BodyId,
        item: u32,
    },
    Bucket {
        sound: bool,
        remaining: Option<Cursor>,
    },
    MatchBody {
        target: BodyId,
        eye: Vec3,
    },
    Block(BlockUse),
}

pub(super) fn targets(
    world: &World,
    owner: PlayerId,
) -> impl Iterator<Item = (BodyId, Entity)> + '_ {
    let identities = world.resource::<Identities>();
    let mount = identities
        .players
        .get(&owner)
        .and_then(|&e| world.get::<riding::Rider>(e))
        .map(|r| r.mount);
    players::active(world)
        .filter(move |&(id, _)| id != owner)
        .map(|(id, entity)| (BodyId::Player(id), entity))
        .chain(
            world
                .resource::<residents::Registry>()
                .0
                .iter()
                .filter(move |&&id| Some(id) != mount)
                .filter_map(move |&id| {
                    identities
                        .creatures
                        .get(&id)
                        .map(|&entity| (BodyId::Creature(id), entity))
                }),
        )
        .filter(|(_, e)| world.get::<BodyPending>(*e).is_none())
}

pub(super) fn nearest_body(
    world: &World,
    owner: PlayerId,
    eye: Vec3,
    direction: Vec3,
    reach: f32,
) -> Option<(BodyId, f32)> {
    targets(world, owner)
        .filter_map(|(id, entity)| {
            let (min, max) = world.get::<PhysicalBody>(entity)?.body.bounds();
            raycast::body_distance(eye, direction, min, max, reach).map(|distance| (id, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn observes(world: &World, target: &sc_world::protocol::Target, hit: &RayHit) -> bool {
    target.cell == hit.cell.to_array()
        && target.value == world.resource::<Terrain>().value(hit.cell)
        && target.revision == terrain_changes::chunk_revision(world, key(hit.cell))
}

impl Cursor {
    fn select(&self, terrain: &Terrain, mode: Mode) -> (Option<RayHit>, bool) {
        let context = &self.context;
        raycast::select(
            raycast::cast(terrain, context.eye, context.direction, mode, self.reach),
            self.nearest.map(|(_, distance)| distance),
        )
    }
    fn melee(&self, terrain: &Terrain) -> Option<melee::Request> {
        if self.context.held.is_some_and(sc_world::slash::machete) {
            return None;
        }
        self.select(terrain, Mode::Interaction)
            .1
            .then_some(self.nearest)
            .flatten()
            .map(|(target, distance)| {
                let a = &self.context;
                let normalized = sc_world::navigation::normalize(a.direction);
                let segment = sc_world::navigation::normalize((a.eye + normalized * 15.) - a.eye);
                melee::Request {
                    player: a.player,
                    target,
                    point: a.eye + distance * segment,
                    direction: a.direction,
                }
            })
    }
}

fn resolve_interaction(
    world: &mut World,
    player: PlayerId,
    survival: bool,
) -> Result<Resolution, String> {
    let Some(context) = world
        .run_system_cached_with(prepare, (player, survival))
        .map_err(|e| format!("Interaction admission system failed: {e}"))??
    else {
        return Ok(Resolution::Done);
    };
    let reach = raycast::reach(survival);
    let nearest = nearest_body(world, player, context.eye, context.direction, reach);
    let cursor = Cursor {
        context,
        reach,
        nearest,
    };
    let a = &cursor.context;
    if a.attack {
        if let Some(request) = cursor.melee(world.resource::<Terrain>()) {
            return Ok(Resolution::Melee(request));
        }
        if !a.dig {
            return Ok(Resolution::Done);
        }
    }
    if a.dig {
        if a.dig_blocked {
            run_edit(world, player, Edit::ClearMiner)?;
            return Ok(Resolution::Done);
        }
    } else if let Some(item) = a.held {
        match item & 1023 {
            160 => return Ok(Resolution::Whistle(a.eye)),
            110 | 245 | 251 | 252 => {
                return Ok(a
                    .touch
                    .then(|| cursor.melee(world.resource::<Terrain>()))
                    .flatten()
                    .map_or(Resolution::Done, Resolution::Melee));
            }
            90 | 91 | 93 => {
                let (gather, body_gather) =
                    cursor.select(world.resource::<Terrain>(), Mode::Gathering);
                let (interaction, body_interaction) =
                    cursor.select(world.resource::<Terrain>(), Mode::Interaction);
                if item & 1023 == 90
                    && body_gather
                    && let Some((target, _)) = nearest
                {
                    return Ok(Resolution::Milk { target, item });
                }
                let observed = if item & 1023 == 90 {
                    gather.as_ref().filter(|hit| {
                        raycast::source(world.resource::<Terrain>().value(hit.cell)).is_some()
                    })
                } else {
                    interaction.as_ref()
                };
                if observed.is_some_and(|hit| {
                    !a.target
                        .as_ref()
                        .is_some_and(|target| observes(world, target, hit))
                }) {
                    return Ok(Resolution::Done);
                }
                let outcome = world
                    .run_system_cached_with(
                        bucket,
                        Bucket {
                            player,
                            item,
                            gather,
                            interaction,
                            body_gather,
                            body_interaction,
                        },
                    )
                    .map_err(|e| format!("Bucket system failed: {e}"))??;
                return Ok(Resolution::Bucket {
                    sound: outcome.changed && item & 1023 != 90,
                    remaining: (!outcome.handled).then_some(cursor),
                });
            }
            _ => {}
        }
    }
    resolve_block_interaction(world, cursor)
}

fn resolve_block_interaction(world: &mut World, cursor: Cursor) -> Result<Resolution, String> {
    let a = &cursor.context;
    let matches = raycast::is_match(a.held);
    let mode = raycast::block_mode(a.held, a.dig);
    let (hit, body_hit) = cursor.select(world.resource::<Terrain>(), mode);
    if body_hit && !a.dig && let Some((target, _)) = cursor.nearest {
        if a.held.is_some_and(|v| v & 1023 == 158) {
            return Ok(Resolution::Saddle(target));
        }
        if matches {
            return Ok(Resolution::MatchBody { target, eye: a.eye });
        }
        if a.touch
            && let Some(request) = cursor.melee(world.resource::<Terrain>())
        {
            return Ok(Resolution::Melee(request));
        }
    }
    let Some((hit, target)) = hit.zip(a.target.as_ref()) else {
        run_edit(world, a.player, Edit::ClearMining)?;
        return Ok(Resolution::Done);
    };
    let observed = observes(world, target, &hit);
    let anchor = a
        .dig_target
        .as_ref()
        .filter(|anchor| &anchor.target == target);
    let continuing = a.dig
        && anchor.is_some_and(|anchor| {
            let terrain = world.resource::<Terrain>();
            let cell = IVec3::from_array(anchor.target.cell);
            if hit.cell == cell {
                terrain.value(cell) == target.value
            } else {
                let min = cell.as_vec3();
                anchor.broken
                    && terrain.get(cell) == 0
                    && raycast::ray_box(a.eye, a.direction, min, min + Vec3::ONE)
                        .is_some_and(|distance| distance < hit.distance)
            }
        });
    if !observed && !continuing {
        run_edit(world, a.player, Edit::ClearMining)?;
        return Ok(Resolution::Done);
    }
    if a.dig {
        // Renew the anchor only when the client observed the exact current
        // block. A held dig may then follow the authority ray beyond that hole.
        if observed && anchor.is_none() {
            run_edit(world, a.player, Edit::TrackDig(target.clone()))?;
        }
        return Ok(Resolution::Mine(hit));
    }
    Ok(Resolution::Block(BlockUse {
        hit,
        held: a.held,
        eye: a.eye,
        direction: a.direction,
    }))
}

fn placement_request(
    world: &World,
    player: PlayerId,
    block: BlockUse,
) -> Option<placement::Request> {
    let item = block.held?;
    let peers = players::active(world)
        .filter(|&(id, _)| id != player)
        .filter_map(|(_, entity)| players::read_entity(world, entity))
        .map(|actor| {
            let (min, max) = actor.bounds(0.2);
            placement::Bounds { min, max }
        })
        .collect();
    Some(placement::Request {
        hit: block.hit,
        direction: block.direction,
        item,
        peers,
    })
}

impl AuthorityWorld {
    pub fn resolve_interaction(
        &mut self,
        player: PlayerId,
        survival: bool,
    ) -> Result<Resolution, String> {
        resolve_interaction(&mut self.world, player, survival)
    }

    pub fn run_world_interaction(
        &mut self,
        rules: Rules,
        player: PlayerId,
        loose_enabled: bool,
        friendly_fire: bool,
    ) -> Result<bool, String> {
        self.prepare_terrain_actions(rules);
        run_action(&mut self.world, player, loose_enabled, friendly_fire)
    }

    pub(crate) fn check_block_parameter(&self, request: &ParameterEdit<'_>) -> Result<IVec3, String> {
        let ParameterEdit { player, target, parameter } = *request;
        let actor = self.player(player).ok_or("Unknown player")?;
        let eye = Vec3::from_array(actor.view.position);
        let direction = actor.input.action_ray.center_or(eye_forward(actor.view.yaw, actor.view.pitch));
        let reach = 15.;
        let nearest =
            nearest_body(&self.world, player, eye, direction, reach).map(|(_, distance)| distance);
        let (hit, _) = raycast::select(
            raycast::cast(self.terrain(), eye, direction, Mode::Digging, reach),
            nearest,
        );
        let hit = hit
            .filter(|hit| hit.distance < 3.)
            .ok_or_else(|| parameter.error("reach"))?;
        if !observes(&self.world, target, &hit) {
            return Err(parameter.error("changed"));
        }
        Ok(hit.cell)
    }

    pub fn edit_block_parameter(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        request: ParameterEdit<'_>,
        fault: &mut Option<String>,
    ) -> Result<(), String> {
        let cell = self.check_block_parameter(&request)?;
        let ParameterEdit { target, parameter, .. } = request;
        let next = parameter
            .apply(target.value)
            .ok_or_else(|| parameter.error("invalid"))?;
        if terrain_changes::stage_edit(&mut self.world, cell, next) {
            self.prepare_terrain_actions(rules);
            terrain_changes::publish_edit(&mut self.world, cell, loose_enabled, fault);
            if matches!(parameter, Parameter::Scalar(Kind::Delay, _)) {
                let face = sc_electric::electricity::CellFace::new(
                    cell.to_array(),
                    sc_electric::electricity::mounted_face(target.value),
                );
                self.world
                    .resource_mut::<circuits::Runtime>()
                    .state
                    .queue_cell(face);
            }
            self.world.resource_mut::<SaveRequest>().record(true);
        }
        Ok(())
    }

    pub fn validate_bench(
        &self,
        id: PlayerId,
        bench: &sc_world::protocol::BenchTarget,
        survival: bool,
    ) -> Result<f32, String> {
        let actor = self.player(id).ok_or("Unknown player")?;
        let p = IVec3::from_array(bench.cell);

        let eye = Vec3::from_array(actor.view.position);
        let forward = actor.input.action_ray.center_or(eye_forward(actor.view.yaw, actor.view.pitch));
        let center = p.as_vec3() + Vec3::splat(0.5);
        let reach = raycast::reach(survival);
        let sees = |direction: Vec3| {
            direction.length_squared() > 0.
                && raycast::cast(self.terrain(), eye, direction, Mode::Interaction, reach)
                    .is_some_and(|hit| hit.cell == p)
        };
        let visible = sees(forward) || sees((center - eye).normalize_or_zero());
        let content = self.terrain().get(p);
        if !visible
            || actor.open_bench != Some(bench.cell)
            || eye.distance(center) > 6.
            || !(content == 27
                && self
                    .table(&bench.cell)
                    .is_some_and(|t| t.identity == bench.identity)
                || matches!(content, 64 | 65)
                    && self
                        .furnace(&bench.cell)
                        .is_some_and(|t| t.identity == bench.identity)
                || matches!(content, 45 | 216)
                    && self
                        .chest(&bench.cell)
                        .is_some_and(|c| c.identity == bench.identity))
        {
            return Err("Container closed, removed or out of reach".into());
        }
        Ok(self.interacting_level(bench.cell))
    }
    fn interacting_level(&self, cell: [i32; 3]) -> f32 {
        let point = IVec3::from_array(cell).as_vec3();
        self.connected()
            .iter()
            .filter_map(|id| self.player(*id))
            .min_by(|a, b| {
                let feet = |a: &crate::simulation::players::Read<'_>| {
                    a.body.as_ref().map_or(
                        Vec3::from_array(a.view.position) - Vec3::Y * sc_world::locomotion::EYE,
                        |b| Vec3::from_array(b.position),
                    )
                };
                feet(a)
                    .distance_squared(point)
                    .total_cmp(&feet(b).distance_squared(point))
            })
            .map_or(1., |a| a.view.level)
    }
}

pub(super) fn run_edit(
    world: &mut World,
    player: PlayerId,
    operation: Edit,
) -> Result<bool, String> {
    world
        .run_system_cached_with(edit, (player, operation))
        .map_err(|error| format!("Interaction edit system failed: {error}"))?
}

pub(super) fn publish_place(world: &mut World, player: PlayerId) {
    world
        .resource_mut::<effects::Outbox>()
        .0
        .push((player, ServerMessage::Effect("place".into())));
}

pub(super) fn run_action(
    world: &mut World,
    player: PlayerId,
    loose_enabled: bool,
    friendly_fire: bool,
) -> Result<bool, String> {
    let survival = world.resource::<Rules>().survival;
    let mut resolution = resolve_interaction(world, player, survival)?;
    loop {
        match resolution {
            Resolution::Done => return Ok(false),
            Resolution::Whistle(eye) => {
                let position = players::read(world, player)
                    .and_then(|p| p.body.as_ref())
                    .map_or(eye, |b| Vec3::from_array(b.position));
                reactions::publish_resident(
                    world,
                    reactions::Operation::Whistle { player, position },
                )?;
                let seed = world.resource::<Rules>().seed;
                let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
                let audio = effects::material_state(world, seed);
                let pitch = -0.2 + 0.2 * audio.pitch.unit();
                let clip = audio.clips.range(1, 3);
                let sound = audio.fixed(
                    format!("Audio/Whistle/Whistle{clip}"),
                    1.,
                    pitch,
                    eye,
                    4.,
                    clock,
                );
                effects::publish_material(world, sound, true)?;
                if survival {
                    run_edit(world, player, Edit::DamageSelected)?;
                }
                return Ok(true);
            }
            Resolution::Melee(request) => {
                melee::run_action(world, request, strikes::Policy { friendly_fire })?;
                return Ok(false);
            }
            Resolution::Mine(hit) => {
                mining::run_action(world, player, hit, loose_enabled)?;
                return Ok(false);
            }
            Resolution::Saddle(target) => {
                if let BodyId::Creature(id) = target
                    && residents::saddle(world, id)?
                {
                    finish_placement(world, player)?;
                }
                return Ok(true);
            }
            Resolution::Milk { target, item } => {
                milk(world, player, target, item)?;
                return Ok(false);
            }
            Resolution::Bucket { sound, remaining } => {
                let result = terrain_changes::publish_shapes(world, loose_enabled);
                if sound {
                    publish_place(world, player);
                }
                result?;
                let Some(cursor) = remaining else {
                    return Ok(true);
                };
                resolution = resolve_block_interaction(world, cursor)?;
            }
            Resolution::MatchBody { target, eye } => {
                if ignition::supports(world, target)
                    && let Some(pitch) = ignition::run_action(
                        world,
                        ignition::Operation::Match {
                            target,
                            attacker: player,
                        },
                    )?
                {
                    finish_match(world, player, eye, Some(pitch))?;
                    return Ok(true);
                }
                run_edit(world, player, Edit::ClearMining)?;
                return Ok(false);
            }
            Resolution::Block(target) => return use_block(world, player, target, loose_enabled),
        }
    }
}

fn finish_placement(world: &mut World, player: PlayerId) -> Result<(), String> {
    run_edit(world, player, Edit::RemoveSelected(1))?;
    publish_place(world, player);
    world.resource_mut::<SaveRequest>().record(true);
    Ok(())
}

fn use_block(
    world: &mut World,
    player: PlayerId,
    target: BlockUse,
    loose_enabled: bool,
) -> Result<bool, String> {
    let cell = target.hit.cell;
    if let Some(bucket) = target.held.filter(|v| matches!(v & 1023, 128 | 129)) {
        let color = (bucket & 1023 == 129).then_some((bucket >> 14) & 15);
        let value = world.resource::<Terrain>().value(cell);
        let painted = sc_world::shapes::repaint(value, color);
        if terrain_changes::stage_edit(world, cell, painted) {
            let mut fault = None;
            terrain_changes::publish_edit(world, cell, loose_enabled, &mut fault);
            if let Some(error) = fault {
                return Err(error);
            }
            if world.resource::<Rules>().survival {
                run_edit(world, player, Edit::DamageSelected)?;
            }
            let seed = world.resource::<Rules>().seed;
            let normal = (target.hit.adjacent - cell).as_vec3();
            effects::publish_debris(world, seed, effects::Debris {
                value: if color.is_some() { painted } else { value },
                position: target.hit.point + normal * 0.04,
                strength: 0.25,
                distance_origin: target.hit.point,
                radius: 16.,
            })?;
            let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
            let audio = effects::material_state(world, seed);
            let pitch = -0.1 + 0.2 * audio.pitch.unit();
            let sound = audio.fixed(
                "Audio/Paint/Paint1".into(),
                0.4,
                pitch,
                target.eye,
                2.,
                clock,
            );
            effects::publish_material(world, sound, true)?;
        }
        return Ok(true);
    }
    if target.held.is_some_and(|value| value & 1023 == 178) {
        if boat::place(world, player, target.hit.point)? {
            finish_placement(world, player)?;
        } else {
            world
                .resource_mut::<effects::Outbox>()
                .0
                .push((player, ServerMessage::Notification("Too many boats".into())));
        }
        return Ok(true);
    }
    if target.hit.face == 4
        && target
            .held
            .is_some_and(|value| matches!(value & 1023, 169 | 171 | 172 | 219))
        && rake(world, player, cell, loose_enabled)?
    {
        return Ok(true);
    }
    if world.resource::<Terrain>().get(cell) == 209 {
        let Some(value) = target.held else {
            return Ok(false);
        };
        let fueled = campfires::run_action(
            world,
            loose_enabled,
            campfires::Operation::Fuel {
                cell,
                value,
                count: 1,
            },
        )?;
        if fueled {
            run_edit(world, player, Edit::RemoveSelected(1))?;
        }
        return Ok(fueled);
    }
    if raycast::is_match(target.held) && light_match(world, cell, loose_enabled)? {
        finish_match(world, player, target.eye, None)?;
        return Ok(true);
    }
    if use_hinged_block(world, cell, loose_enabled)?
        || use_electric_block(world, cell, loose_enabled)?
    {
        players::statistics_mut(world, player)?.blocks_interacted += 1;
        return Ok(true);
    }
    if let Some(message) = open_world_container(world, player, cell)? {
        players::statistics_mut(world, player)?.blocks_interacted += 1;
        world
            .resource_mut::<effects::Outbox>()
            .0
            .push((player, message));
        return Ok(true);
    }
    let Some(request) = placement_request(world, player, target) else {
        return Ok(false);
    };
    placement::run_action(world, player, request, loose_enabled)
}

fn rake(
    world: &mut World,
    player: PlayerId,
    cell: IVec3,
    loose_enabled: bool,
) -> Result<bool, String> {
    let value = world.resource::<Terrain>().value(cell);
    let (replacement, sound, offset, strength) = match value & 1023 {
        2 => (168, "Audio/Impacts/Dirt", 1.25, 0.5),
        8 => (2, "Audio/Impacts/Plant", 1.2, 0.75),
        _ => return Ok(false),
    };
    if !terrain_changes::stage_edit(world, cell, (value & !1023) | replacement) {
        return Ok(false);
    }
    let mut fault = None;
    terrain_changes::publish_edit(world, cell, loose_enabled, &mut fault);
    let seed = world.resource::<Rules>().seed;
    let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
    let position = cell.as_vec3();
    if let Some(sound) =
        effects::material_state(world, seed).select(sound, 0.5, 0., position, 3., clock)
    {
        effects::publish_material(world, sound, true)?;
    }
    effects::publish_debris(
        world,
        seed,
        effects::Debris {
            value,
            position: position + Vec3::new(0.5, offset, 0.5),
            strength,
            distance_origin: position,
            radius: 16.,
        },
    )?;
    if world.resource::<Rules>().survival {
        run_edit(world, player, Edit::DamageSelected)?;
    }
    fault.map_or(Ok(true), Err)
}

fn light_match(world: &mut World, cell: IVec3, loose_enabled: bool) -> Result<bool, String> {
    let value = world.resource::<Terrain>().value(cell);
    if munitions::ignite_fuse(world, cell.to_array(), value)? {
        return Ok(true);
    }
    fires::run_action(
        world,
        loose_enabled,
        fires::Operation::Ignite { cell, expand: 1. },
    )
}

fn finish_match(
    world: &mut World,
    player: PlayerId,
    eye: Vec3,
    pitch: Option<f32>,
) -> Result<(), String> {
    run_edit(world, player, Edit::RemoveSelected(1))?;
    let pitch = pitch.unwrap_or_else(|| ignition::take_match_pitch(world));
    effects::publish_blast(
        world,
        sc_world::blast::Effect::Sound {
            directory: "Audio/Match".into(),
            pitch,
            position: eye.to_array(),
            minimum: 1.,
        },
    )
}

fn use_hinged_block(world: &mut World, cell: IVec3, loose_enabled: bool) -> Result<bool, String> {
    let terrain = world.resource::<Terrain>();
    let id = terrain.get(cell);
    if !matches!(id, 56..=58 | 166 | 194) && !sc_electric::trapdoor::is_trapdoor(id) {
        return Ok(false);
    }
    let value = terrain.value(cell);
    let wired = |p| circuits::connected(terrain, p, terrain.value(p));
    let locked = !matches!(id, 56 | 83 | 166)
        && (wired(cell) || door_partner(terrain, cell, id).is_some_and(wired));
    if !locked {
        set_hinged(world, cell, value ^ sc_electric::trapdoor::OPEN, loose_enabled)?;
    }
    Ok(true)
}

fn door_partner(terrain: &Terrain, cell: IVec3, id: u16) -> Option<IVec3> {
    [cell + IVec3::Y, cell - IVec3::Y]
        .into_iter()
        .find(|&part| sc_world::block_updates::door(id) && terrain.get(part) == id)
}

pub(super) fn set_hinged(
    world: &mut World,
    cell: IVec3,
    value: u32,
    loose_enabled: bool,
) -> Result<(), String> {
    let terrain = world.resource::<Terrain>();
    let id = terrain.get(cell);
    if let Some(other) = door_partner(terrain, cell, id) {
        terrain_changes::change_terrain(world, other, value);
    }
    terrain_changes::change_terrain(world, cell, value);
    terrain_changes::publish_shapes(world, loose_enabled)?;
    let cue = if value & sc_electric::trapdoor::OPEN == 0 {
        "Audio/Doors/DoorClose"
    } else {
        "Audio/Doors/DoorOpen"
    };
    let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
    let seed = world.resource::<Rules>().seed;
    let audio = effects::material_state(world, seed);
    let pitch = -0.1 + 0.2 * audio.pitch.unit();
    let sound = audio.fixed(cue.into(), 0.7, pitch, cell.as_vec3(), 4., clock);
    effects::publish_material(world, sound, true)
}

fn use_electric_block(world: &mut World, cell: IVec3, loose_enabled: bool) -> Result<bool, String> {
    let value = world.resource::<Terrain>().value(cell);
    let seed = world.resource::<Rules>().seed;
    let next = match value & 1023 {
        141 => sc_electric::electricity::set_data(value, (value >> 14) ^ 1),
        142 => {
            if circuits::press_button(world, cell, value) {
                circuits::publish_click(world, seed, cell)?;
            }
            return Ok(true);
        }
        _ if sc_electric::electricity::rotatable(value) => sc_electric::logic_gates::rotate(value),
        _ => return Ok(false),
    };
    let mut fault = None;
    terrain_changes::edit(world, cell, next, loose_enabled, &mut fault);
    let click = circuits::publish_click(world, seed, cell);
    fault.map_or(click.map(|()| true), Err)
}

fn open_world_container(
    world: &mut World,
    player: PlayerId,
    block: IVec3,
) -> Result<Option<ServerMessage>, String> {
    use inventories::{Contents, Store};
    let cell = block.to_array();
    let revision = world.resource::<terrain_changes::Revision>().0;
    let seed = world.resource::<Rules>().seed ^ (block.x as u32).wrapping_mul(397) ^ block.z as u32;
    let existing = stores::get(world, &cell).map(|store| &store.contents);
    let (message, contents) = match world.resource::<Terrain>().get(block) {
        id @ (45 | 216) => (
            ServerMessage::OpenChest(cell),
            (!matches!(existing, Some(Contents::Chest(_))))
                .then(|| Contents::Chest(sc_world::chest::Chest::for_block(id, revision, seed))),
        ),
        64 | 65 => (
            ServerMessage::OpenFurnace(cell),
            (!matches!(existing, Some(Contents::Furnace(_))))
                .then(|| Contents::Furnace(sc_world::furnace::Furnace::new(2, revision, seed))),
        ),
        27 => (
            ServerMessage::OpenBench(cell),
            (!matches!(existing, Some(Contents::Table(_))))
                .then(|| Contents::Table(sc_world::crafting_table::Table::new(3, revision, seed))),
        ),
        _ => return Ok(None),
    };
    if let Some(contents) = contents {
        stores::set(
            world,
            Store {
                cell,
                level: 1.,
                contents,
            },
        )?;
    }
    run_edit(world, player, Edit::OpenBench(cell))?;
    Ok(Some(message))
}

fn milk(world: &mut World, player: PlayerId, target: BodyId, item: u32) -> Result<(), String> {
    let BodyId::Creature(creature) = target else {
        return Ok(());
    };
    let eligible = world
        .resource::<Identities>()
        .creatures
        .get(&creature)
        .and_then(|&entity| world.get::<CreatureIdentity>(entity))
        .and_then(|body| {
            world
                .resource::<Catalog>()
                .creatures
                .milking
                .get(&body.model)
        })
        .is_some_and(|profile| profile.udder.is_some());
    if !eligible {
        return Ok(());
    }
    if let Some(target) = brains::body_frame(world, BodyId::Player(player)) {
        reactions::publish_resident(
            world,
            reactions::Operation::Herd {
                caller: creature,
                target,
                time: 20.,
                persistent: true,
            },
        )?;
    }
    let Some(success) = residents::milk_creature(world, creature)? else {
        return Ok(());
    };
    world.resource_mut::<SaveRequest>().record(success);
    let position = players::read(world, player)
        .map(|player| Vec3::from_array(player.view.position))
        .ok_or("Milking player is missing")?;
    let call = if success {
        crate::creature_reactions::VoiceCall::Idle
    } else {
        crate::creature_reactions::VoiceCall::Pain
    };
    reactions::publish_resident(world, reactions::Operation::Voice { creature, call })?;
    if success
        && run_edit(
            world,
            player,
            Edit::ReplaceSelected {
                expected: item,
                value: (item & !1023) | 110,
            },
        )?
    {
        let clock = world.resource::<timeflow::WorldTime>().calendar.game_time;
        let seed = world.resource::<Rules>().seed;
        let sound = effects::material_state(world, seed).fixed(
            "Audio/Milked".into(),
            1.,
            0.,
            position,
            2.,
            clock,
        );
        effects::publish_material(world, sound, true)?;
    }
    Ok(())
}
