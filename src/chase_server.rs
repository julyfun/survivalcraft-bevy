//! Shared-Core creature frames and ordered brain/attack integration.
use crate::{
    authority::{Actor, Core, Creature},
    creature_chase::{self, Body},
    creature_motion::Rotation,
    locomotion::BodyId,
};
use bevy::math::Vec3;
fn hash(id: BodyId) -> i32 {
    let encoded = match id {
        BodyId::Player(id) => id << 1,
        BodyId::Creature(id) => (id << 1) | 1,
    };
    (crate::noise::hash(encoded as u32 ^ 0x48415348) & 0x7fff_ffff) as i32
}
impl Core {
    pub(crate) fn actor_chase_frame(&self, a: &Actor) -> Option<Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = BodyId::Player(a.view.id);
        Some(Body {
            id,
            position: Vec3::from_array(body.position),
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye: body.eye_with_yaw(a.view.yaw),
            rotation: Rotation::yaw(a.view.yaw),
            category: crate::combat::data().profiles["Player"].category,
            player: true,
            added: self.connected.contains(&a.view.id),
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: hash(id),
        })
    }
    pub(crate) fn creature_chase_frame(&self, a: &Creature) -> Option<Body> {
        let body = a.body.as_ref()?;
        let (min, max) = body.bounds();
        let id = BodyId::Creature(a.view.id);
        let position = Vec3::from_array(body.position);
        let rotation = a
            .navigation
            .as_ref()
            .map_or_else(|| Rotation::yaw(a.view.yaw), |n| n.rotation);
        let axes = rotation.axes();
        let eye = if self
            .simulation
            .model_profiles()
            .fish
            .contains_key(&a.view.model)
        {
            crate::fish_model::eye(position, axes[1], rotation.forward(), body.profile.size)
        } else {
            position
                + axes[1] * 0.95 * body.profile.size[1]
                + rotation.forward() * 0.45 * body.profile.size[2]
        };
        Some(Body {
            id,
            position,
            velocity: Vec3::from_array(body.velocity),
            min,
            max,
            eye,
            rotation,
            category: crate::creature_escape::data()
                .profiles
                .get(&a.view.model)
                .map_or(2, |p| p.category),
            player: false,
            added: true,
            health: a.view.health,
            immersion: body.immersion_depth,
            parent: None,
            standing: body.standing_body,
            hash: hash(id),
        })
    }
    pub(crate) fn chase_frame(&self, id: BodyId) -> Option<Body> {
        match id {
            BodyId::Player(id) => self.actor_chase_frame(self.players.get(&id)?),
            BodyId::Creature(id) => {
                self.creature_chase_frame(self.creatures.iter().find(|a| a.view.id == id)?)
            }
        }
    }
    pub(crate) fn creature_attack_voice(&mut self, id: u64) {
        self.creature_voice(id, crate::creature_reactions::VoiceCall::Attack);
    }
}
pub(crate) fn template(name: &str) -> &str {
    // Legacy residents used the baked model's default skin as their identity.
    // Convert those explicit aliases only when simulation resumes.
    match name {
        "Cow" => "Cow_Brown",
        "Bull" => "Bull_Brown",
        "Horse" => "Horse_Bay",
        "Wolf" => "Wolf_Gray",
        _ => name,
    }
}
pub(crate) fn chase_profile(name: &str) -> Option<&'static creature_chase::Profile> {
    creature_chase::profiles().get(name).filter(|p| p.chase)
}

impl Core {
    pub(crate) fn update_creature_brains(&mut self) {
        let dt = self.sim_dt;
        // Original SubsystemTime callbacks run before all Default components.
        let feed_deliveries: Vec<_> = self
            .creatures
            .iter()
            .enumerate()
            .filter_map(|(index, a)| {
                let n = a.navigation.as_ref()?;
                let f = n.random_feed.as_ref()?;
                if !f
                    .pending
                    .iter()
                    .any(|&time| time >= 0. && self.calendar.game_time >= time)
                {
                    return None;
                }
                let position = n.chase.as_ref().and_then(|c| {
                    c.target.and_then(|id| {
                        self.chase_frame(id)
                            .map_or_else(|| c.retained_target_position(), |b| Some(b.position))
                    })
                });
                Some((index, position))
            })
            .collect();
        for (index, target) in feed_deliveries {
            self.creatures[index]
                .navigation
                .as_mut()
                .unwrap()
                .random_feed
                .as_mut()
                .unwrap()
                .dispatch(self.calendar.game_time, target);
        }
        let mode = self.mode() as u8;
        use crate::{
            creature_behavior as behavior, creature_fear as fear,
            creature_reactions::{VoiceCall, select_voice},
        };
        if let Some((id, result)) = self.paths.poll(&self.world, self.calendar.game_time)
            && let Some(b) = self
                .creatures
                .iter_mut()
                .find(|a| a.view.id == id)
                .and_then(|a| a.navigation.as_mut())
                .and_then(|n| n.behavior.as_mut())
        {
            b.path.result = result;
        }
        // Freeze Default-phase geometry once. Nearby lookups preserve body-area
        // registration order; damage updates health for subsequent brains.
        let mut frames: std::collections::BTreeMap<_, _> = self
            .players
            .values()
            .filter_map(|a| self.actor_chase_frame(a))
            .chain(
                self.creatures
                    .iter()
                    .filter_map(|a| self.creature_chase_frame(a)),
            )
            .filter(|b| b.added)
            .map(|b| (b.id, b))
            .collect();
        let herds: std::collections::BTreeMap<_, _> = self
            .creatures
            .iter()
            .filter_map(|a| {
                fear::data()
                    .profiles
                    .get(&a.view.model)
                    .map(|p| (BodyId::Creature(a.view.id), p.herd.as_str()))
            })
            .collect();
        let food_index: std::collections::HashMap<_, _> = self
            .pickables
            .items
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id, i))
            .collect();
        for index in 0..self.creatures.len() {
            let id = self.creatures[index].view.id;
            let name = self.creatures[index].view.model.clone();
            let Some(profile) = crate::navigation::data().profiles.get(&name) else {
                continue;
            };
            let seed = self.config.seed ^ id as u32;
            let a = &mut self.creatures[index];
            let state = a.navigation.get_or_insert_with(|| {
                crate::creature_navigation::State::new(
                    seed ^ 0x50494c54,
                    seed ^ 0x4c4f434f,
                    a.view.yaw,
                )
            });
            state.initialize(profile);
            a.body.as_mut().unwrap().profile.walk = state.motion.speeds[0];
            let me = self.creature_chase_frame(&self.creatures[index]).unwrap();
            let radius =
                chase_profile(&name).map_or(16., |p| p.day_range.max(p.night_range).max(30.));
            let mut bodies: Vec<_> = self
                .body_space
                .around(me.position, radius)
                .into_iter()
                .filter_map(|id| frames.get(&id).cloned())
                .collect();
            // An out-of-area target is still an existing entity, not removed.
            if let Some(target) = self.creatures[index]
                .navigation
                .as_ref()
                .and_then(|n| n.chase.as_ref())
                .and_then(|c| c.target)
                .and_then(|id| frames.get(&id))
                && !bodies.iter().any(|b| b.id == target.id)
            {
                bodies.push(target.clone());
            }
            let a = &mut self.creatures[index];
            let standing = a.body.as_ref().unwrap().standing.is_some();
            let immersion = a.body.as_ref().unwrap().immersion_factor;
            let size = Vec3::from_array(a.body.as_ref().unwrap().profile.size);
            let mass = a.body.as_ref().unwrap().profile.mass;
            let change = a.life.as_ref().map_or(0., |l| l.change);
            let hit = a.model_state.as_ref().is_some_and(|m| m.hit);
            let mut n = a.navigation.take().unwrap();
            n.attack_order = false;
            n.look_at = None;
            let Some(idle_profile) = crate::creature_roaming::profiles().get(&name) else {
                n.pilot.stop(me.position);
                self.creatures[index].navigation = Some(n);
                continue;
            };
            debug_assert_eq!(
                [idle_profile.walk, idle_profile.look],
                behavior::data()
                    .profiles
                    .get(&name)
                    .map_or([false, false], |p| [p.walk, p.look])
            );
            if idle_profile.fly && n.fly.is_none() {
                n.fly = Some(crate::creature_roaming::State::new(seed ^ 0x464c5952));
            }
            if idle_profile.swim && n.swim.is_none() {
                n.swim = Some(crate::creature_roaming::State::new(seed ^ 0x53574d52));
            }
            let mut b = n.behavior.take().unwrap_or_else(|| {
                behavior::State::new([
                    seed ^ 0x57414c4b,
                    seed ^ 0x4c4f4f4b,
                    seed ^ 0x50415448,
                    seed ^ 0x4c4f4f50,
                ])
            });
            b.initialize_components(
                &mut n.pilot,
                me.position,
                [idle_profile.walk, idle_profile.look],
            );
            let fp = fear::data().profiles.get(&name).filter(|p| p.run);
            if fp.is_some() && n.fear.is_none() {
                n.fear = Some(fear::State::new(seed ^ 0x46454152));
            }
            let xp = crate::creature_escape::data().profiles.get(&name).unwrap();
            if xp.fly && n.fly_escape.is_none() {
                n.fly_escape = Some(crate::creature_escape::Fly::new(seed ^ 0x464c5941));
            }
            if xp.swim && n.swim_escape.is_none() {
                n.swim_escape = Some(crate::creature_escape::Swim::new(seed ^ 0x53574d41));
            }
            let cp = chase_profile(&name);
            if cp.is_some() && n.chase.is_none() {
                n.chase = Some(creature_chase::State::new(seed ^ 0x43484153));
            }
            let hp = crate::milking::profile(&name).and_then(|p| p.herd.as_ref());
            if hp.is_some() && n.herd.is_none() {
                n.herd = Some(crate::herding::State::new(seed ^ 0x48455244));
            }
            let ep = crate::animal_eating::data().profiles.get(&name);
            if ep.is_some() && n.eating.is_none() {
                n.eating = Some(crate::animal_eating::State::new(seed ^ 0x45415450));
            }
            let rp = crate::random_feed::profiles().get(&name);
            if rp.is_some() && n.random_feed.is_none() {
                n.random_feed = Some(crate::random_feed::State::new(seed ^ 0x52464545));
            }
            if let Some(r) = n.random_feed.as_mut() {
                r.initialize();
            }
            let lp = crate::eggs::data().profiles.get(&name);
            if lp.is_some() && n.laying.is_none() {
                n.laying = Some(crate::lay_egg::State::new(seed ^ 0x4c415945));
            }
            let li = n.laying.as_ref().map_or(0., |s| s.importance);
            let ri = n.random_feed.as_ref().map_or(0., |r| r.importance);
            let ei = n.eating.as_ref().map_or(0., |e| e.importance);
            let fi = n.fear.as_ref().map_or(0., |f| f.importance);
            let ci = n.chase.as_ref().map_or(0., |c| c.importance);
            // Stable equal-priority order: Walk, Look, RunAway, Chase, Herd, EatPickable, RandomFeed, LayEgg.
            // Original hash-code ordering is process dependent.
            let hi = n.herd.as_ref().map_or(0., |h| h.importance);
            let ai = n.fly.as_ref().map_or(0., |s| s.importance);
            let wi = n.swim.as_ref().map_or(0., |s| s.importance);
            let xi = n.fly_escape.as_ref().map_or(0., |s| s.importance);
            let si = n.swim_escape.as_ref().map_or(0., |s| s.importance);
            let selected = crate::herding::selected(
                me.health > 0.,
                [
                    b.walk.importance,
                    b.look.importance,
                    fi,
                    ci,
                    hi,
                    ei,
                    ri,
                    li,
                    ai,
                    wi,
                    xi,
                    si,
                ],
            );
            let fear_active = selected == Some(2);
            let chase_active = selected == Some(3);
            let mut idle = b.update_components(
                &self.world,
                &mut n.pilot,
                &behavior::Context {
                    position: me.position,
                    standing,
                    immersion,
                    health: me.health,
                    embedded: a.body.as_ref().unwrap().embedded_in_ice(),
                    time: self.calendar.game_time,
                    dt,
                },
                fi.max(ci)
                    .max(hi)
                    .max(ei)
                    .max(ri)
                    .max(li)
                    .max(ai)
                    .max(wi)
                    .max(xi)
                    .max(si),
                [idle_profile.walk, idle_profile.look],
            );
            for (fly, state, slot) in [(true, n.fly.as_mut(), 8), (false, n.swim.as_mut(), 9)] {
                if let Some(state) = state {
                    idle += state.update(
                        &crate::roaming_server::Environment {
                            terrain: &self.world,
                            light: &self.lighting,
                        },
                        &mut b.path,
                        &mut n.pilot,
                        &crate::creature_roaming::Context {
                            position: me.position,
                            center: 0.5 * (me.min + me.max),
                            dt,
                            active: selected == Some(slot),
                            fly,
                        },
                    );
                }
            }
            for _ in 0..idle {
                let tone = select_voice(
                    &mut n.voice,
                    seed ^ 0x564f4943,
                    &name,
                    VoiceCall::Idle,
                    self.calendar.game_time,
                );
                self.emit_creature_tone(tone, me.position);
            }
            b.path.update_with_search(
                &mut b.path_random,
                &mut n.pilot,
                &crate::creature_path::Context {
                    time: self.calendar.game_time,
                    position: me.position,
                    walk: n.motion.speeds[0],
                    size,
                    auto_interact: cp.map_or(0., |p| p.auto_interact),
                },
                |request, result| self.paths.queue(id, request, result),
            );
            if let (Some(f), Some(p)) = (n.fear.as_mut(), fp) {
                f.active = fear_active;
                let attacker = f
                    .attacker
                    .and_then(|id| frames.get(&id))
                    .map(|b| fear::Attacker {
                        position: b.position,
                        health: b.health,
                        added: b.added,
                    });
                let mut sum = Vec3::ZERO;
                let mut count = 0;
                if !p.herd.is_empty() {
                    for id in self.body_space.around(me.position, p.herd_range) {
                        if let Some(other) = frames.get(&id)
                            && other.health > 0.
                            && herds.get(&id).is_some_and(|h| *h == p.herd)
                        {
                            let delta = me.position - other.position;
                            if crate::navigation::dot(delta, delta) < p.herd_range * p.herd_range {
                                sum += other.position;
                                count += 1;
                            }
                        }
                    }
                }

                if f.update(
                    &self.world,
                    &mut b.path,
                    &fear::Context {
                        position: me.position,
                        health: me.health,
                        change,
                        dt,
                        attacker,
                        herd: (count > 0).then(|| sum / count as f32),
                    },
                ) {
                    let tone = select_voice(
                        &mut n.voice,
                        seed ^ 0x564f4943,
                        &name,
                        VoiceCall::Pain,
                        self.calendar.game_time,
                    );
                    self.emit_creature_tone(tone, me.position);
                    self.make_noise(Some(me.id), me.position, 0.25, 6.);
                }
            }
            if let Some(s) = n.fly_escape.as_mut() {
                let threats: Vec<_> = self
                    .body_space
                    .around(me.position, 16.)
                    .into_iter()
                    .filter_map(|id| {
                        frames.get(&id).map(|b| crate::creature_escape::Threat {
                            position: b.position,
                            category: b.category,
                            mine: id == me.id,
                        })
                    })
                    .collect();
                let actions = s.update(
                    &crate::roaming_server::Environment {
                        terrain: &self.world,
                        light: &self.lighting,
                    },
                    &mut b.path,
                    &crate::creature_escape::FlyContext {
                        position: me.position,
                        forward: me.rotation.forward(),
                        health: me.health,
                        change,
                        time: self.calendar.game_time,
                        active: selected == Some(10),
                        threats: &threats,
                    },
                );
                if let Some(pitch) = actions.wings {
                    self.creature_wings(me.position, pitch);
                    let tone = select_voice(
                        &mut n.voice,
                        seed ^ 0x564f4943,
                        &name,
                        VoiceCall::Pain,
                        self.calendar.game_time,
                    );
                    self.emit_creature_tone(tone, me.position);
                    self.make_noise(Some(me.id), me.position, 0.25, 6.);
                }
            }
            if let Some(s) = n.swim_escape.as_mut() {
                let herd = fear::data().profiles.get(&name).and_then(|p| {
                    crate::herding::center(
                        &p.herd,
                        p.herd_range,
                        me.position,
                        frames.iter().filter_map(|(id, b)| {
                            matches!(id, BodyId::Creature(_)).then_some((
                                b.position,
                                b.health,
                                herds.get(id).copied(),
                            ))
                        }),
                    )
                });
                let attacker = s
                    .attacker
                    .and_then(|id| frames.get(&id))
                    .map(|b| b.position);
                s.update(
                    &crate::roaming_server::Environment {
                        terrain: &self.world,
                        light: &self.lighting,
                    },
                    &mut b.path,
                    &crate::creature_escape::SwimContext {
                        position: me.position,
                        center: me.center(),
                        health: me.health,
                        change,
                        dt,
                        active: selected == Some(11),
                        attacker,
                        herd,
                    },
                );
            }
            let mut voices = Vec::new();
            if let (Some(chase), Some(p)) = (n.chase.as_mut(), cp) {
                chase.active = chase_active;
                let context = creature_chase::Context {
                    me: &me,
                    bodies: &bodies,
                    time: self.calendar.game_time,
                    dt,
                    light: self.calendar.view(self.elapsed).sky,
                    mode,
                    fixed: true,
                    hit_moment: hit,
                    feed_available: n.random_feed.is_some(),
                    reach: if self.config.survival { 5. } else { 7.5 },
                };
                let mut actions = chase.begin_update(&context, &self.world);
                if let Some((target, point, direction)) = actions.hit {
                    let miner = n
                        .combat
                        .get_or_insert_with(|| crate::combat::Miner::new(seed ^ 0x4d494e52));
                    let health = self.npc_melee(
                        &crate::npc_combat::Source {
                            body: &me,
                            mass,
                            template: &name,
                        },
                        miner,
                        target,
                        point,
                        direction,
                    );
                    chase.complete_hit(target, health);
                    if let Some(body) = frames.get_mut(&target) {
                        body.health = health;
                    }
                }
                chase.finish_update(p, &context, &mut b.path, &mut n.pilot, &mut actions);
                if let Some(time) = actions.feed_at
                    && let Some(f) = n.random_feed.as_mut()
                {
                    f.pending.push(time);
                }
                n.attack_order = actions.attack;
                n.look_at = actions.look;
                voices = actions.voices;
            }
            let herd_idle =
                if let (Some(h), Some(p)) = (n.herd.as_mut(), fear::data().profiles.get(&name)) {
                    let idle = h.update(
                        &mut b.path,
                        &crate::herding::Context {
                            active: selected == Some(4),
                            periodic: crate::vitals::periodic(
                                self.calendar.game_time,
                                dt,
                                1.,
                                f64::from((me.hash % 256) as f32 / 256.),
                            ),
                            dt,
                            position: me.position,
                            look: n.motion.look,
                        },
                        || {
                            crate::herding::center(
                                &p.herd,
                                p.herd_range,
                                me.position,
                                frames.iter().filter_map(|(id, b)| {
                                    matches!(id, BodyId::Creature(_)).then_some((
                                        b.position,
                                        b.health,
                                        herds.get(id).copied(),
                                    ))
                                }),
                            )
                        },
                    );
                    if let Some(order) = h.look_order {
                        n.motion.look_order = order;
                    }
                    idle
                } else {
                    0
                };
            let eating = if let (Some(e), Some(p)) = (n.eating.as_mut(), ep) {
                e.update(
                    &mut b.path,
                    &mut crate::animal_eating::Items {
                        all: &mut self.pickables.items,
                        index: &food_index,
                    },
                    p,
                    &crate::animal_eating::Context {
                        position: me.position,
                        eye: me.eye,
                        time: self.calendar.game_time,
                        dt,
                        active: selected == Some(5),
                        periodic: crate::vitals::periodic(
                            self.calendar.game_time,
                            dt,
                            0.25,
                            f64::from(me.hash % 100) * 0.01,
                        ),
                    },
                )
            } else {
                crate::animal_eating::Actions::default()
            };
            if eating.consumed {
                self.save_requested = true;
            }
            if eating.look_at.is_some() {
                n.look_at = eating.look_at;
            }
            b.look_random_order |= eating.look_random;
            let random_feed = if let (Some(f), Some(&auto)) = (n.random_feed.as_mut(), rp) {
                f.update(
                    &mut b.path,
                    &crate::random_feed::Context {
                        position: me.position,
                        forward: me.rotation.forward(),
                        active: selected == Some(6),
                        standing,
                        dt,
                        auto,
                    },
                    |x, z| self.world.top_height(x, z),
                )
            } else {
                crate::random_feed::Actions::default()
            };
            b.look_random_order |= random_feed.look_random;
            let laying = if let (Some(s), Some(&frequency)) = (n.laying.as_mut(), lp) {
                s.update(
                    &mut b.path,
                    &crate::lay_egg::Context {
                        position: me.position,
                        forward: me.rotation.forward(),
                        up: me.rotation.axes()[1],
                        right: me.rotation.right(),
                        min: me.min,
                        max: me.max,
                        look: n.motion.look,
                        clock: self.calendar.game_time,
                        dt,
                        active: selected == Some(7),
                        standing,
                    },
                    frequency,
                    crate::eggs::egg_type(&name).map(|e| e.index),
                    |x, z| self.world.top_height(x, z),
                )
            } else {
                crate::lay_egg::Actions::default()
            };
            if let Some(look) = laying.look {
                n.motion.look_order = look;
            }
            n.behavior = Some(b);
            self.creatures[index].navigation = Some(n);
            for voice in voices {
                match voice {
                    creature_chase::Voice::Idle => self.creature_idle(id),
                    creature_chase::Voice::Attack => self.creature_attack_voice(id),
                }
            }
            for _ in 0..herd_idle {
                self.creature_idle(id);
            }
            if let Some(egg) = laying.egg {
                self.egg_laid(egg);
            }
            for sound in random_feed.sounds {
                match sound {
                    crate::random_feed::Sound::Idle => self.creature_idle(id),
                    crate::random_feed::Sound::Footstep => self.creature_footfall(id, 2.),
                }
            }
            for sound in eating.sounds {
                match sound {
                    crate::animal_eating::Sound::IdleRecent => {
                        self.creature_voice(id, VoiceCall::IdleRecent)
                    }
                    crate::animal_eating::Sound::Footstep => self.creature_footfall(id, 2.),
                }
            }
        }
    }
    pub(crate) fn update_creature_contacts(&mut self) {
        let dt = self.sim_dt;
        let mode = self.mode() as u8;
        // Original Body collision invokes both components on every contact.
        let contacts = self.body_contacts.clone();
        for (one, two) in contacts {
            for (me, target) in [(one, two), (two, one)] {
                let BodyId::Creature(id) = me else { continue };
                let Some(me) = self.chase_frame(me) else {
                    continue;
                };
                let Some(target) = self.chase_frame(target) else {
                    continue;
                };
                let a = self.creatures.iter_mut().find(|a| a.view.id == id).unwrap();
                if crate::creature_escape::data()
                    .profiles
                    .get(&a.view.model)
                    .is_some_and(|p| p.fly)
                {
                    let seed = self.config.seed ^ id as u32;
                    let state = a.navigation.get_or_insert_with(|| {
                        crate::creature_navigation::State::new(
                            seed ^ 0x50494c54,
                            seed ^ 0x4c4f434f,
                            a.view.yaw,
                        )
                    });
                    state
                        .fly_escape
                        .get_or_insert_with(|| crate::creature_escape::Fly::new(seed ^ 0x464c5941))
                        .collided(me.health);
                }
                let Some(p) = chase_profile(&a.view.model) else {
                    continue;
                };
                let Some(n) = a.navigation.as_mut() else {
                    continue;
                };
                let Some(chase) = n.chase.as_mut() else {
                    continue;
                };
                let c = creature_chase::Context {
                    me: &me,
                    bodies: &[],
                    time: self.calendar.game_time,
                    dt,
                    light: self.calendar.view(self.elapsed).sky,
                    mode,
                    fixed: true,
                    hit_moment: false,
                    feed_available: n.random_feed.is_some(),
                    reach: if self.config.survival { 5. } else { 7.5 },
                };
                n.collision_jump = n.collision_jump.max(chase.collided(p, &c, &target));
            }
        }
    }
}
