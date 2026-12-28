use super::*;
use sc_world::{pathfinding, raycast};

#[derive(Clone)]
pub(super) struct Alert {
    team: FactionId,
    victim: PlayerId,
    source: BodyId,
    at: Vec3,
}
impl Population {
    pub(in crate::simulation) fn attacked(
        &mut self,
        victim: PlayerId,
        source: BodyId,
        at: Vec3,
        now: f64,
    ) {
        if let Some(&team) = self.members.get(&victim) {
            if let Some(town) = self.towns.iter_mut().find(|t| t.faction == team) {
                town.next_birth = town.next_birth.max(now + 120.);
            }
            self.alerts.push(Alert {
                team,
                victim,
                source,
                at,
            });
        }
    }
}

struct Threat {
    target: BodyId,
    last_seen: Vec3,
    until: f64,
}
#[derive(Component, Default)]
pub(in crate::simulation) struct Brain {
    threat: Option<Threat>,
    path: Vec<Vec3>,
    repath: f64,
}

struct Policy {
    distance: f32,
    range: f32,
    spread: f32,
    // Recovery after a shot. The weapon still enforces its own draw and cooldown.
    recovery: f64,
}
const BOW: Policy = Policy {
    distance: 15.,
    range: 28.,
    spread: 0.018,
    recovery: 1.7,
};
const GUN: Policy = Policy {
    distance: 24.,
    range: 44.,
    spread: 0.012,
    recovery: 2.1,
};
const SCOPED: Policy = Policy {
    distance: 36.,
    range: 64.,
    spread: 0.007,
    recovery: 2.2,
};

fn face(input: &mut Input, d: Vec3) {
    input.yaw = (-d.x).atan2(-d.z);
    input.pitch = d.y.atan2(d.xz().length()).clamp(-1.55, 1.55);
}

impl Brain {
    fn walk(
        &mut self,
        terrain: &Terrain,
        now: f64,
        body: &PhysicalBody,
        goal: Vec3,
        input: &mut Input,
    ) {
        let pos = Vec3::from_array(body.body.position);
        if pos.distance_squared(goal) < 0.8 {
            return;
        }
        if now >= self.repath {
            self.repath = now + 1.;
            self.path = pathfinding::search(
                terrain,
                &pathfinding::Search {
                    start: pos,
                    end: goal,
                    size: Vec3::from_array(body.body.profile.size),
                    range: 0.8,
                    budget: 96,
                    ignore: false,
                    climb: false,
                },
            )
            .path;
        }
        while self
            .path
            .last()
            .is_some_and(|p| p.distance_squared(pos) < 0.2)
        {
            self.path.pop();
        }
        if let Some(&next) = self.path.last() {
            face(input, next - pos);
            input.pitch = 0.;
            input.axes[2] = -0.8;
            input.jump = body.grounded && next.y > pos.y + 0.45;
        }
    }
}

type Actors = (
    &'static Identity,
    &'static Villager,
    &'static CharacterValues,
    &'static Equipment,
    &'static Actions,
    &'static Conditions,
    &'static mut Brain,
    &'static mut Controller,
);

pub(in crate::simulation) fn drive(
    frame: Res<Frame>,
    time: Res<timeflow::WorldTime>,
    terrain: Res<Terrain>,
    ids: Res<Identities>,
    mut population: ResMut<Population>,
    bodies: Query<(&PhysicalBody, &Life), With<Simulated>>,
    mut actors: Query<Actors, With<Simulated>>,
) {
    let alerts = std::mem::take(&mut population.alerts);
    let lookup = |target| {
        let entity = match target {
            BodyId::Player(id) => ids.players.get(&id),
            BodyId::Creature(id) => ids.creatures.get(&id),
        }?;
        bodies
            .get(*entity)
            .ok()
            .filter(|(_, life)| life.health > 0.)
            .map(|(b, _)| b)
    };
    let now = frame.age;
    let daylight = time.calendar.view(now).sky > 0.4;
    for (identity, resident, values, equipment, actions, conditions, mut brain, mut controller) in
        &mut actors
    {
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        let Some(body) = lookup(identity.id) else {
            continue;
        };
        let pos = Vec3::from_array(body.body.position);
        let home = Vec3::from_array(resident.home) - Vec3::Y * EYE;
        let eye = body.body.eye_with_yaw(values.yaw);
        controller.last_input = frame.tick;
        controller.input = Input {
            active: true,
            yaw: values.yaw,
            pitch: values.pitch,
            selected: values.selected,
            cancel_aim: actions.weapon.binding.is_some(),
            ..default()
        };
        let input = &mut controller.input;
        if let Some((alert, enemy)) = alerts
            .iter()
            .filter(|a| {
                Some(&a.team) == population.members.get(&id)
                    && a.at.distance_squared(pos) <= 48. * 48.
            })
            .filter_map(|a| lookup(a.source).map(|enemy| (a, enemy)))
            .max_by_key(|(a, _)| a.victim == id)
        {
            brain.threat = Some(Threat {
                target: alert.source,
                last_seen: Vec3::from_array(enemy.body.position),
                until: now + 12.,
            });
            brain.repath = now;
        }
        if conditions.sleep_blocked() {
            continue;
        }
        let target = brain
            .threat
            .as_ref()
            .filter(|t| {
                t.until > now
                    && pos.distance_squared(home) < 96. * 96.
                    && !matches!(t.target,BodyId::Player(other) if population.allies(id,other))
            })
            .and_then(|t| lookup(t.target));
        let (Some(enemy), Some(threat)) = (target, brain.threat.as_mut()) else {
            if brain.threat.take().is_some() {
                brain.repath = now;
            }
            let phase = (now as u64 / 18 + id) % 4;
            let mut goal = home;
            if daylight && phase != 0 && !conditions.fatigue.as_ref().is_some_and(|f| f.rest < 0.3)
            {
                let [x, z] = resident.outward;
                let front = Vec3::new(x as f32, 0., z as f32);
                goal += front * 5. + front.cross(Vec3::Y) * ((phase as f32 - 2.) * 3.);
            }
            brain.walk(&terrain, now, body, goal, input);
            continue;
        };
        let (lo, hi) = enemy.body.bounds();
        let center = (lo + hi) * 0.5;
        let distance = eye.distance(center);
        if distance > 80. || raycast::segment(&terrain, eye, center).is_some() {
            let goal = threat.last_seen;
            brain.walk(&terrain, now, body, goal, input);
            continue;
        }
        threat.until = now + 12.;
        threat.last_seen = Vec3::from_array(enemy.body.position);
        let item = equipment.inventory.slot(usize::from(values.selected)).value;
        let scoped = plugin_items::has_attachment(item);
        let bow = item & 1023 == 191;
        let policy = match item & 1023 {
            191 => &BOW,
            212 if scoped => &SCOPED,
            212 => &GUN,
            _ => continue,
        };
        let mut rng = Random::new(hash(id as u32));
        let desired = policy.distance * (0.8 + 0.4 * rng.unit());
        if distance > policy.range || (distance > desired + 2. && actions.weapon.binding.is_none())
        {
            let goal = threat.last_seen;
            brain.walk(&terrain, now, body, goal, input);
            if distance > policy.range || input.axes[2] != 0. {
                continue;
            }
        }
        let flight = distance / if bow { 28. } else { 120. };
        let mut aim = center - eye
            + (Vec3::from_array(enemy.body.velocity) - Vec3::from_array(body.body.velocity))
                * flight;
        aim.y += 4.9 * flight * flight;
        face(input, aim);
        if distance < desired - 2. {
            let back = pos + Quat::from_rotation_y(input.yaw) * Vec3::Z * 1.5;
            if pathfinding::passable(
                &terrain,
                pos,
                back,
                Vec3::from_array(body.body.profile.size),
            ) && raycast::segment(&terrain, eye, back + Vec3::Y * EYE).is_none()
            {
                input.axes[2] = 0.6;
            }
        }
        let last = actions.weapon.last_action;
        let mut error = Random::new(hash(id as u32 ^ (last * 1000.) as u32));
        let recovery = policy.recovery * (0.9 + 0.2 * f64::from(error.unit()));
        if (last > 0. && frame.game_time - last < recovery) || (!scoped && actions.weapon.blocked) {
            continue;
        }
        if scoped && distance > 8. {
            input.axes[2] = 0.;
            if actions.weapon.zoom_level == 0 {
                input.zoom_steps = 1;
                continue;
            }
            if frame.game_time - actions.weapon.zoom_since
                < f64::from(sc_world::weapon_aim::SCOPE_SETTLE_SECS)
            {
                continue;
            }
        }
        let muzzle = if scoped && actions.weapon.zoom_level > 0 {
            eye
        } else {
            eye + Quat::from_rotation_y(input.yaw) * Vec3::new(0.3, -0.2, 0.)
        };
        let obstructed = population.members.keys().any(|&ally| {
            if ally == id || !population.allies(id, ally) {
                return false;
            }
            let Some(friend) = lookup(BodyId::Player(ally)) else {
                return false;
            };
            let (min, max) = friend.body.bounds();
            raycast::ray_box(muzzle, aim, min, max).is_some_and(|t| t <= 1.)
        });
        if obstructed {
            continue;
        }
        input.yaw += (2. * error.unit() - 1.) * policy.spread;
        input.pitch += (2. * error.unit() - 1.) * policy.spread;
        input.cancel_aim = false;
        let ready = if bow {
            (item >> 14) & 15 == 15
        } else {
            (item >> 14) & 4 != 0
        };
        input.aim = !scoped && (!ready || actions.weapon.binding.is_none());
        input.fire_weapon = scoped;
    }
}
