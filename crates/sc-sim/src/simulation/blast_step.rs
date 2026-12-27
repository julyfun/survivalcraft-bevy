//! Resident pressure and projectile updates with synchronous ECS effects.
use super::{entities::*, *};
use sc_world::{
    blast::Effect,
    explosions::{self, BlastBody, BlastPickable, Debris, Dynamics, World as _},
    inventory::Slot,
    projectiles::{self, BodyHit, Projectile},
    protocol::ServerMessage,
    terrain::{RayHit, key},
};

pub(super) fn run(
    world: &mut World,
    loose_enabled: bool,
    friendly_fire: bool,
) -> Result<(), String> {
    if world.resource::<exploding::DeferredBlasts>().0.is_empty()
        && !fires::has_work(world)
        && !munitions::has_fuses(world)
        && !flight::has_projectiles(world)
        && !exploding::has_work(world)
        && !ignition::has_work(world)
    {
        return Ok(());
    }
    let dt = world.resource::<Frame>().dt;
    let time = world.resource::<timeflow::WorldTime>();
    let clock = munitions::Clock {
        elapsed: time.elapsed,
        time: time.calendar.game_time,
        dt,
    };
    let mut environment = Environment {
        world,
        loose_enabled,
        friendly_fire,
        fault: None,
    };
    environment.fault = exploding::prepare_bodies(environment.world).err();
    for bomb in munitions::poll_projectile_bombs(environment.world, Some(clock))? {
        if sc_world::fireworks::supported(bomb.value) {
            environment.explode_fireworks(Vec3::from_array(bomb.position), bomb.value);
        } else {
            environment.try_explode_block(
                Vec3::from_array(bomb.position).floor().as_ivec3(),
                bomb.value,
            );
        }
    }
    let survival = environment.survival();
    if let Err(error) = exploding::admit_deferred_blasts(environment.world, survival) {
        environment.fault.get_or_insert(error);
    }
    for point in munitions::tick_fuses(environment.world, dt)? {
        let cell = IVec3::from_array(point);
        environment.try_explode_block(cell, environment.terrain().value(cell));
    }
    if exploding::has_work(environment.world) {
        environment.solve_pressure()?;
    }
    flight::begin(environment.world, clock.elapsed, dt)?;
    let mut resume = None;
    while let Some(call) = flight::step(environment.world, resume.take())? {
        resume = Some(flight::dispatch(call, &mut environment)?);
    }
    flight::finish(environment.world)?;
    environment.fault.map_or(Ok(()), Err)
}

fn ids(world: &World) -> impl Iterator<Item = BodyId> + '_ {
    world
        .resource::<ConnectedPlayers>()
        .0
        .iter()
        .copied()
        .map(BodyId::Player)
        .chain(
            world
                .resource::<residents::Registry>()
                .0
                .iter()
                .copied()
                .map(BodyId::Creature),
        )
}

fn body(world: &World, id: BodyId) -> Option<&sc_world::locomotion::Body> {
    let entity = brains::entity(world, id)?;
    if world.get::<BodyPending>(entity).is_some() {
        return None;
    }
    Some(&world.get::<PhysicalBody>(entity)?.body)
}

fn template(world: &World, id: BodyId) -> Option<&str> {
    match id {
        BodyId::Player(_) => Some("Player"),
        BodyId::Creature(_) => Some(
            &world
                .get::<CreatureIdentity>(brains::entity(world, id)?)?
                .model,
        ),
    }
}

fn pickable_inputs(world: &World) -> Vec<BlastPickable> {
    items::pickables(world)
        .map(|item| BlastPickable {
            value: item.value,
            count: item.count as i32,
            position: item.position,
            velocity: item.velocity,
            to_remove: item.removed,
        })
        .collect()
}

struct Environment<'w> {
    world: &'w mut World,
    loose_enabled: bool,
    friendly_fire: bool,
    fault: Option<String>,
}

impl Environment<'_> {
    fn terrain(&self) -> &Terrain {
        self.world.resource::<Terrain>()
    }

    fn survival(&self) -> Option<bool> {
        self.fault
            .is_none()
            .then_some(self.world.resource::<Rules>().survival)
    }

    fn emit(&mut self, effect: Effect) {
        if let Err(error) = effects::publish_blast(self.world, effect) {
            self.fault.get_or_insert(error);
        }
    }

    fn noise(&mut self, position: Vec3, loudness: f32, range: f32) {
        if self.fault.is_none()
            && let Err(error) = reactions::publish_resident(
                self.world,
                reactions::Operation::Noise {
                    source: None,
                    position,
                    loudness,
                    range,
                },
            )
        {
            self.fault = Some(error);
        }
    }

    fn queue_explosion(&mut self, request: explosions::Request) {
        let survival = self.survival();
        if let Err(error) = exploding::admit_request(self.world, request, survival) {
            self.fault.get_or_insert(error);
        }
        self.world.resource_mut::<SaveRequest>().record(true);
    }

    fn explode_fireworks(&mut self, position: Vec3, value: u32) {
        let mut offsets = [Vec3::ZERO; 3];
        let pitch = {
            let random = &mut self
                .world
                .resource_mut::<blast_runtime::Runtime>()
                .bullet_random;
            for offset in &mut offsets {
                *offset = Vec3::new(-3. + 6. * random.unit(), -15., -3. + 6. * random.unit());
            }
            -0.4 * random.unit()
        };
        for offset in offsets {
            if projectiles::World::ray(self, position, position + offset, true).is_some() {
                return;
            }
        }
        let serial = self
            .world
            .resource_mut::<effects::VisualSequence>()
            .allocate();
        let seed = self.world.resource::<Frame>().tick as u32 ^ serial as u32;
        self.emit(Effect::Fireworks {
            position: position.to_array(),
            data: value >> 14,
            seed,
            serial,
        });
        self.emit(Effect::Sound {
            directory: "Audio/FireworksPop".into(),
            pitch,
            position: position.to_array(),
            minimum: 80.,
        });
        self.noise(position, 1., 60.);
    }

    fn try_explode_block(&mut self, cell: IVec3, value: u32) -> bool {
        let props = explosions::properties(value);
        let pressure = props.pressure[((value >> 14) & 15) as usize];
        if pressure <= 0. {
            return false;
        }
        self.queue_explosion(explosions::Request {
            cell: cell.to_array(),
            pressure,
            incendiary: props.incendiary,
            silent: false,
        });
        true
    }

    fn ignite_fuse(&mut self, cell: IVec3) {
        let value = self.terrain().value(cell);
        if let Err(error) = munitions::ignite_fuse(self.world, cell.to_array(), value) {
            self.fault = Some(error);
        }
    }

    fn set_fire(&mut self, target: BodyId, attacker: Option<u64>, duration: f32) {
        if self.fault.is_none()
            && let Err(error) = ignition::run_action(
                self.world,
                ignition::Operation::Set {
                    target,
                    attacker,
                    duration,
                },
            )
        {
            self.fault = Some(error);
        }
    }

    fn injure(&mut self, target: BodyId, amount: f32, cause: &str) {
        if let Some(survival) = self.survival()
            && let Err(error) = life::injure_resident(
                self.world,
                life::Injury {
                    target,
                    amount,
                    cause: cause.into(),
                    ignore: false,
                },
                survival,
            )
        {
            self.fault = Some(error);
        }
    }

    fn egg_impact(&mut self, value: u32, position: Vec3, owner: Option<u64>) {
        let rules = self.world.resource::<Rules>();
        let (seed, creative) = (rules.seed, !rules.survival);
        let (outcome, save) = blast_runtime::roll_egg_impact(self.world, seed, value, creative);
        self.world.resource_mut::<SaveRequest>().record(save);
        match outcome {
            Ok(sc_world::eggs::Impact::Spawn { index, yaw }) => {
                let template = self.world.resource::<Catalog>().creatures.egg_types[index as usize]
                    .template
                    .clone();
                if residents::spawn_from_template(self.world, seed, &template, position, yaw, 0.25)
                    .is_ok()
                {
                    self.world.resource_mut::<SaveRequest>().record(true);
                }
            }
            Ok(sc_world::eggs::Impact::TooMany) => {
                if let Some(owner) = owner.filter(|id| id & 1 == 0) {
                    let player = owner >> 1;
                    if self
                        .world
                        .resource::<ConnectedPlayers>()
                        .0
                        .contains(&player)
                    {
                        self.world.resource_mut::<effects::Outbox>().0.push((
                            player,
                            ServerMessage::CreatureNotice(sc_world::eggs::Notice::TooManyCreatures),
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    fn body_inputs(&self) -> Vec<(BodyId, BlastBody)> {
        let survival = self.world.resource::<Rules>().survival;
        ids(self.world)
            .filter_map(|id| {
                let body = body(self.world, id)?;
                let life = self.world.get::<Life>(brains::entity(self.world, id)?)?;
                let (min, max) = body.bounds();
                Some((
                    id,
                    BlastBody {
                        position: body.position,
                        bounds_min: min.to_array(),
                        bounds_max: max.to_array(),
                        mass: body.profile.mass,
                        impulse: body.total_impulse,
                        shaking: body.shaking,
                        health: Some(life.health),
                        invulnerable: matches!(id, BodyId::Player(_)) && !survival,
                        hitpoints: None,
                        fire: ignition::supports(self.world, id)
                            .then(|| ignition::body_fire_duration(self.world, id)),
                    },
                ))
            })
            .collect()
    }

    fn solve_pressure(&mut self) -> Result<(), String> {
        let (bodies, inputs): (Vec<_>, Vec<_>) = self.body_inputs().into_iter().unzip();
        let mut dynamics = Dynamics {
            bodies: inputs,
            pickables: pickable_inputs(self.world),
            projectiles: flight::projectiles(self.world)
                .map(|projectile| Debris {
                    value: projectile.value,
                    position: projectile.position,
                    velocity: projectile.velocity,
                    angular: projectile.angular,
                    stop: projectile.stop,
                    incendiary: projectile.incendiary,
                    trail: projectile.trail.as_ref().map(|trail| explosions::Trail {
                        size: trail.size,
                        duration: trail.duration,
                    }),
                })
                .collect(),
        };
        let listener = self
            .world
            .resource::<ConnectedPlayers>()
            .0
            .first()
            .and_then(|&id| players::read(self.world, id))
            .map_or(Vec3::ZERO, |player| Vec3::from_array(player.view.position));
        let old_projectile_count = dynamics.projectiles.len();
        exploding::begin(self.world, &mut dynamics, listener)?;
        let mut resume = None;
        while let Some(call) = exploding::step(self.world, resume.take())? {
            resume = Some(exploding::dispatch(call, self)?);
        }
        let Some(batch) = exploding::finish(self.world)? else {
            return Ok(());
        };
        for (id, after) in bodies.into_iter().zip(&batch.dynamics.bodies) {
            self.apply_body(id, after)?;
        }
        items::apply_pickable_dynamics(self.world, &batch.dynamics.pickables);
        flight::apply_projectile_dynamics(self.world, &batch.dynamics.projectiles)?;
        let elapsed = self.world.resource::<timeflow::WorldTime>().elapsed;
        for debris in batch
            .dynamics
            .projectiles
            .into_iter()
            .skip(old_projectile_count)
        {
            flight::add_projectile(self.world, debris, elapsed, None)?;
        }
        let post = batch.post;
        if post.noise_range > 0. {
            self.noise(
                IVec3::from_array(post.sound_position).as_vec3(),
                1.,
                post.noise_range,
            );
        }
        let center = batch
            .processed
            .first()
            .ok_or("Blast batch produced no processed explosion")?
            .cell;
        self.emit(Effect::Explosion {
            center,
            particles: post.particles,
            sound: post.sound,
            pitch: post.pitch,
            sound_position: post.sound_position,
        });
        self.world.resource_mut::<SaveRequest>().record(true);
        Ok(())
    }

    fn apply_body(&mut self, id: BodyId, after: &BlastBody) -> Result<(), String> {
        let entity = brains::entity(self.world, id).ok_or("Blast body is missing")?;
        {
            let mut physical = self
                .world
                .get_mut::<PhysicalBody>(entity)
                .ok_or("Blast body is missing")?;
            physical.body.total_impulse = after.impulse;
            physical.body.shaking = after.shaking;
        }
        if let Some(health) = after.health {
            let current = self
                .world
                .get::<Life>(entity)
                .ok_or("Blast health target is missing")?
                .health;
            self.injure(id, (current - health).max(0.), "Blasted by explosion");
        }
        if let Some(duration) = after.fire
            && duration > ignition::body_fire_duration(self.world, id)
        {
            self.set_fire(id, None, duration);
        }
        Ok(())
    }
}
impl explosions::World for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain().value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        if !sc_core::is_valid_y(p.y)
            || !self.terrain().chunks.contains_key(&key(p))
            || self.value(p) == value
        {
            return;
        }
        let old = self.value(p);
        if old & 1023 != value & 1023 {
            munitions::remove_fuse(self.world, p.to_array());
        }
        terrain_changes::change_terrain(self.world, p, value);
        terrain_changes::flush(self.world, self.loose_enabled, &mut self.fault);
    }
    fn drops(&mut self, value: u32, next: u32, tool: u32) -> Vec<Slot> {
        terrain_changes::drop_values(self.world, value, next, tool)
    }
    fn on_explosion(&mut self, p: IVec3, pressure: f32) {
        let value = self.value(p);
        if value & 1023 == 8
            && pressure
                > explosions::properties(8).resilience
                    * self
                        .world
                        .resource_mut::<blast_runtime::Runtime>()
                        .grass_random
                        .unit()
        {
            self.change(p, 2);
        }
        let props = explosions::properties(value);
        if props.behaviors.contains("ExplosivesBlockBehavior")
            && props.pressure[((value >> 14) & 15) as usize] > 0.
            && (pressure / props.resilience).clamp(0., 1.) > 0.01
            && munitions::fuse_random_mut(self.world).unit() < 0.5
        {
            self.ignite_fuse(p);
        }
    }
    fn ignite(&mut self, p: IVec3, expand: f32) {
        if self.fault.is_none()
            && let Err(error) = fires::run_action(
                self.world,
                self.loose_enabled,
                fires::Operation::Ignite { cell: p, expand },
            )
        {
            self.fault = Some(error);
        }
    }
    fn refresh_dynamics(&mut self, d: &mut Dynamics) {
        d.pickables = pickable_inputs(self.world);
    }
}
impl projectiles::World for Environment<'_> {
    fn ready(&self, p: IVec3) -> bool {
        self.terrain().chunks.contains_key(&key(p))
    }
    fn ray(&self, start: Vec3, end: Vec3, collidable: bool) -> Option<RayHit> {
        sc_world::raycast::segment_matching(self.terrain(), start, end, |v| {
            !collidable || self.terrain().collidable[(v & 1023) as usize]
        })
    }
    fn body_ray(&self, start: Vec3, end: Vec3) -> Option<BodyHit> {
        let distance = explosions::length(end - start);
        let dir = if distance > 0. {
            (end - start) * (1. / distance)
        } else {
            Vec3::X
        };
        let mut best = None;
        for id in ids(self.world) {
            if let Some(b) = body(self.world, id) {
                let (min, max) = b.bounds();
                if let Some(d) = sc_world::raycast::box_distance(
                    start,
                    dir,
                    min - Vec3::splat(0.2),
                    max + Vec3::splat(0.2),
                ) && d <= distance
                    && best.as_ref().is_none_or(|h: &BodyHit| d < h.distance)
                {
                    best = Some(BodyHit {
                        id: ignition::encoded(id),
                        distance: d,
                        point: start + dir * d,
                    });
                }
            }
        }
        best
    }
    fn on_hit_as(
        &mut self,
        terrain: Option<&RayHit>,
        _body: Option<&BodyHit>,
        p: &mut Projectile,
    ) -> bool {
        let mut stop = false;
        for behavior in explosions::properties(p.value)
            .behaviors
            .split(',')
            .map(str::trim)
        {
            match behavior {
                "ArrowBlockBehavior" => {
                    if explosions::length(Vec3::from_array(p.velocity)) > 10. {
                        let chance = match (p.value >> 14) & 15 {
                            0 => 0.2,
                            3 | 6 => 0.,
                            4 => 0.5,
                            5 => 0.05,
                            _ => 0.1,
                        };
                        stop |= self
                            .world
                            .resource_mut::<blast_runtime::Runtime>()
                            .arrow_random
                            .unit()
                            < chance;
                    }
                }
                "ImpactExplosivesBlockBehavior" => {
                    stop |= self.try_explode_block(
                        Vec3::from_array(p.position).floor().as_ivec3(),
                        p.value,
                    );
                }
                "BulletBlockBehavior" => {
                    let mut disintegrate = true;
                    if let Some(hit) = terrain {
                        let value = self.value(hit.cell);
                        let speed = explosions::length(Vec3::from_array(p.velocity));
                        if speed > 30. {
                            self.try_explode_block(hit.cell, value);
                        }
                        if sc_world::pickables::properties(value).density >= 1.5 && speed > 30. {
                            let buckshot = ((p.value >> 14) & 15) == 2;
                            if self
                                .world
                                .resource_mut::<blast_runtime::Runtime>()
                                .bullet_random
                                .unit()
                                < if buckshot { 0.25 } else { 1. }
                            {
                                let pitch = -0.2
                                    + 0.4
                                        * self
                                            .world
                                            .resource_mut::<blast_runtime::Runtime>()
                                            .bullet_random
                                            .unit();
                                self.emit(Effect::Sound {
                                    directory: "Audio/Ricochets".into(),
                                    pitch,
                                    position: hit.cell.as_vec3().to_array(),
                                    minimum: if buckshot { 4. } else { 8. },
                                });
                                disintegrate = false;
                            }
                        }
                    }
                    stop |= disintegrate;
                }
                "EggBlockBehavior" => {
                    self.egg_impact(p.value, Vec3::from_array(p.position), p.owner);
                    stop = true;
                }
                "FireworksBlockBehavior" => {
                    stop = true;
                }
                _ => {}
            }
        }
        stop
    }
    fn on_hit_by(&mut self, hit: &RayHit, p: &mut Projectile) {
        let struck = self.value(hit.cell);
        if struck & 1023 == 147 {
            self.try_explode_block(hit.cell, struck);
        } else if matches!(struck & 1023, 142 | 144 | 199) {
            let seed = self.world.resource::<Rules>().seed;
            if self.fault.is_none()
                && let Err(error) = circuits::projectile_hit(self.world, seed, hit.cell, hit.point)
            {
                self.fault = Some(error);
            }
        }
        // Chest block behavior is registered explicitly rather than via generic block attributes.
        let collected = if sc_world::chest::accepts_drops(self.value(hit.cell)) && !p.removed {
            let seed = self.world.resource::<Rules>().seed;
            match stores::ensure_chest(self.world, hit.cell, seed)
                .map(|mut chest| chest.acquire(p.value, 1))
            {
                Ok(left) => left == 0,
                Err(error) => {
                    self.fault = Some(error);
                    false
                }
            }
        } else {
            false
        };
        if collected {
            p.removed = true;
            self.world.resource_mut::<SaveRequest>().record(true);
            self.emit(Effect::Sound {
                directory: "Audio/PickableCollected".into(),
                pitch: 0.,
                position: p.position,
                minimum: 3.,
            });
        }
        let props = explosions::properties(self.value(hit.cell));
        for name in props.behaviors.split(',').map(str::trim) {
            if name == "CampfireBlockBehavior" && !p.removed && self.fault.is_none() {
                match campfires::run_action(
                    self.world,
                    self.loose_enabled,
                    campfires::Operation::Fuel {
                        cell: hit.cell,
                        value: p.value,
                        count: 1,
                    },
                ) {
                    Ok(consumed) => p.removed = consumed,
                    Err(error) => self.fault = Some(error),
                }
            }
            if name == "ElectricBlockBehavior"
                && !sc_electric::electricity::supported(self.value(hit.cell))
            {
                self.world
                    .resource_mut::<blast_runtime::Runtime>()
                    .unsupported
                    .insert(name.into());
            }
        }
    }
    fn attack(
        &mut self,
        id: u64,
        point: Vec3,
        direction: Vec3,
        mut power: f32,
        owner: Option<u64>,
    ) {
        if let Some(owner) = owner {
            let owner = decoded(owner);
            if body(self.world, owner).is_some() {
                if self.fault.is_none()
                    && let Err(error) = ranged::attack(
                        self.world,
                        ranged::Hit {
                            target: decoded(id),
                            owner,
                            point,
                            direction,
                            power,
                        },
                        strikes::Policy {
                            friendly_fire: self.friendly_fire,
                        },
                    )
                {
                    self.fault = Some(error);
                }
                return;
            }
        }
        let id = decoded(id);
        let Some(template) = template(self.world, id) else {
            self.fault = Some("Attacked creature template is missing".into());
            return;
        };
        let attack = self
            .world
            .resource::<Catalog>()
            .creatures
            .attack_resilience(template);
        if power > 0. {
            if let BodyId::Player(player) = id {
                power = self.armor_power(player, power);
                let Some(actor) = players::read(self.world, player) else {
                    self.fault = Some("Explosion target player is missing".into());
                    return;
                };
                power /= actor
                    .level_factors(self.world.resource::<Rules>().mode)
                    .resilience;
            }
            self.world
                .resource_mut::<blast_runtime::Runtime>()
                .attack_random
                .range(0, 5);
            let damage = power / attack;
            if damage > 0. {
                self.world
                    .resource_mut::<blast_runtime::Runtime>()
                    .attack_random
                    .unit();
            }
            if power > 0. {
                let random = explosions::random_direction(
                    &mut self
                        .world
                        .resource_mut::<blast_runtime::Runtime>()
                        .attack_random,
                ) * 0.1;
                let impulse = explosions::normalized(direction + random + Vec3::Y * 0.2) * 2.;
                let Some(mut physical) = brains::entity(self.world, id)
                    .and_then(|entity| self.world.get_mut::<PhysicalBody>(entity))
                else {
                    self.fault = Some("Blast body is missing".into());
                    return;
                };
                let b = &mut physical.body;
                b.total_impulse = (Vec3::from_array(b.total_impulse) + impulse).to_array();
                b.stun_time = b.stun_time.max(0.2);
            }
            self.injure(id, damage, "Attacked");
        }
    }
    fn can_burn_body(&self, id: u64) -> bool {
        ignition::supports(self.world, decoded(id))
    }
    fn burn_body(&mut self, id: u64, duration: f32, owner: Option<u64>) {
        self.set_fire(decoded(id), owner, duration);
    }
    fn destroy(&mut self, p: IVec3) {
        self.change(p, 0);
    }
    fn water_surface(&self, p: IVec3) -> Option<f32> {
        sc_world::fluids::surface(self.terrain(), p).map(|v| v.0)
    }
    fn on_fire(&self, p: IVec3) -> bool {
        crate::blast::terrain_on_fire(self.terrain(), p)
    }
    fn pickable(&mut self, value: u32, position: [f32; 3], stuck: Option<[f32; 16]>) {
        let elapsed = self.world.resource::<timeflow::WorldTime>().elapsed;
        items::spawn_pickable(
            self.world,
            value,
            1,
            position,
            Some([0.; 3]),
            stuck,
            elapsed,
        );
    }
    fn effect(&mut self, effect: projectiles::Effect) {
        match effect {
            projectiles::Effect::Explosion(r) => self.queue_explosion(r),
            projectiles::Effect::Splash { magma, position } => self.emit(Effect::Splash {
                magma,
                position: position.to_array(),
            }),
            projectiles::Effect::Sound {
                kind,
                pitch,
                position,
            } => self.emit(Effect::Sound {
                directory: if kind == "splash" {
                    "Audio/Splashes"
                } else {
                    "Audio/Sizzles"
                }
                .into(),
                pitch,
                position: position.to_array(),
                minimum: if kind == "splash" { 6. } else { 3. },
            }),
            projectiles::Effect::Debris { value, position } => {
                let seed = self.world.resource::<Rules>().seed;
                match effects::publish_debris(
                    self.world,
                    seed,
                    effects::Debris {
                        value,
                        position,
                        strength: 1.,
                        distance_origin: position,
                        radius: 160.,
                    },
                ) {
                    Ok(emitted) => self.world.resource_mut::<SaveRequest>().record(emitted),
                    Err(error) => {
                        self.fault.get_or_insert(error);
                    }
                }
            }
            projectiles::Effect::Noise { position } => self.noise(position, 0.25, 6.),
            projectiles::Effect::Removed { id } => {
                // ProjectileStep owns the registration receipt at this source boundary.
                let _ = id;
            }
            projectiles::Effect::Impact { .. } | projectiles::Effect::Trail { .. } => {}
        }
    }
}

fn decoded(id: u64) -> BodyId {
    if id & 1 == 0 {
        BodyId::Player(id >> 1)
    } else {
        BodyId::Creature(id >> 1)
    }
}

impl Environment<'_> {
    fn armor_power(&mut self, player: u64, power: f32) -> f32 {
        if self.fault.is_some() {
            return 0.;
        }
        let result = physiology::update(
            self.world,
            physiology::Pass::Gear(physiology::Request {
                player,
                operation: physiology::Operation::Armor(power),
            }),
        )
        .and_then(|results| {
            results
                .into_iter()
                .next()
                .ok_or_else(|| "Player gear result is missing".to_owned())?
        });
        match result {
            Ok(power) => power,
            Err(error) => {
                self.fault = Some(error);
                0.
            }
        }
    }
}

impl AuthorityWorld {
    pub fn run_blast_step(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        friendly_fire: bool,
    ) -> Result<(), String> {
        self.prepare_terrain_actions(rules);
        run(&mut self.world, loose_enabled, friendly_fire)
    }
}
