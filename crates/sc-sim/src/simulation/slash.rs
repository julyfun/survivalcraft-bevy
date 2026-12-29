//! Advance a melee swing during normal movement. Contacts use the same
//! body registry, damage policy and item wear as other melee attacks.
use super::{entities::*, *};
use sc_world::{
    locomotion, protocol::ActionRay, raycast,
    slash::{Clip, Moves, View},
};

#[derive(Resource)]
pub(super) struct Clips {
    current: Moves,
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    modified: Option<std::time::SystemTime>,
}

impl Default for Clips {
    fn default() -> Self {
        Self {
            current: Moves::bundled(),
            #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
            modified: None,
        }
    }
}

impl Clips {
    // Resolve only on attack edges. An in-flight swing owns a copy of the old clip.
    fn next(&mut self) -> Moves {
        #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
        if let Ok(root) = sc_world::asset_files::find_assets() {
            let path = root.join("actions/melee.json");
            if let Ok(meta) = path.metadata()
                && let Ok(stamp) = meta.modified()
                && self.modified != Some(stamp)
                && meta.len() <= 4096
                && let Ok(bytes) = std::fs::read(path)
            {
                self.modified = Some(stamp);
                match Moves::parse(&bytes) {
                    Ok(clip) => self.current = clip,
                    Err(error) => warn!("Invalid melee moves: {error}"),
                }
            }
        }
        self.current
    }
}

#[derive(Clone)]
pub(super) struct Swing {
    pub view: View,
    pub power: f32,
    pub item: u32,
    pub worn: bool,
    selected: u8,
    stage: usize,
    buffered: Option<ActionRay>,
    feet: Vec3,
    hits: Vec<BodyId>,
}

// Recovery is over. Keep only the next step, without blocking use or mining.
#[derive(Clone, Copy)]
pub(super) struct FollowUp {
    selected: u8,
    item: u32,
    stage: usize,
    buffered: Option<ActionRay>,
    until: f64,
}

#[derive(Clone, Copy)]
struct Sweep {
    view: View,
    before: Vec3,
    after: Vec3,
    fold: f32,
    facing: f32,
    dt: f32,
}

impl Sweep {
    fn contact(
        self,
        terrain: &Terrain,
        min: Vec3,
        max: Vec3,
        motion: Vec3,
    ) -> Option<(f32, Vec3, Vec3)> {
        let [start, end] = self.view.clip.contact;
        let lo = self.view.elapsed.max(start);
        let hi = (self.view.elapsed + self.dt).min(end);
        if hi < lo || self.dt <= 0. {
            return None;
        }
        // Subdivide the swept blade, not just its tip. Bound the relative movement
        // per sample below the blade thickness, including the moving target.
        let radius = self.view.clip.radius;
        let relative = (self.after - self.before - motion).length() / self.dt;
        let steps =
            (((hi - lo) * (14. / (end - start) + relative) / radius).ceil() as u32).clamp(1, 256);
        for i in 0..=steps {
            let elapsed = lo + (hi - lo) * i as f32 / steps as f32;
            let u = (elapsed - self.view.elapsed) / self.dt;
            let feet = self.before.lerp(self.after, u);
            let (hand, tip) = View {
                elapsed,
                ..self.view
            }
            .blade(feet, self.fold, self.facing);
            let delta = tip - hand;
            let past = motion * (1. - u);
            let pad = Vec3::splat(radius);
            let Some(t) =
                raycast::ray_box(hand + past, delta, min - pad, max + pad).filter(|t| *t <= 1.)
            else {
                continue;
            };
            let point = (hand + delta * t + past).clamp(min, max) - past;
            let chest = feet + Vec3::Y * (1.14 - 0.58 * self.fold);
            if locomotion::sweep_fraction(terrain, chest, point - chest, 0.01) >= 1.
                && locomotion::sweep_fraction(terrain, hand, point - hand, 0.01) >= 1.
            {
                return Some((elapsed, point, delta.normalize()));
            }
        }
        None
    }
}

pub(super) fn update(
    world: &mut World,
    player: PlayerId,
    entity: Entity,
    friendly_fire: bool,
) -> Result<bool, String> {
    let frame = *world.resource::<Frame>();
    let controller = world
        .get::<Controller>(entity)
        .ok_or("Missing slash input")?;
    let input = &controller.input;
    let values = world
        .get::<CharacterValues>(entity)
        .ok_or("Missing slash stance")?;
    let selected = values.selected;
    let level = values.level;
    let item = world
        .get::<Equipment>(entity)
        .ok_or("Missing melee equipment")?
        .inventory
        .item(usize::from(selected))
        .unwrap_or(0);
    let active = controller.active(frame.tick)
        && !input.cancel_aim
        && world.get::<Life>(entity).is_some_and(|l| l.health > 0.)
        && !world
            .get::<Conditions>(entity)
            .is_some_and(Conditions::sleep_blocked);
    let blade = sc_world::slash::machete(item);
    let pressed = (input.fire_weapon || (blade && input.use_item && input.action_ray.is_touch()))
        .then_some(input.action_ray);
    let mut actions = world
        .get_mut::<Actions>(entity)
        .ok_or("Missing slash actions")?;
    if actions.slash.is_none() && actions.follow_up.is_none() && pressed.is_none() {
        return Ok(false);
    }
    if !active || (!blade && item != 0) {
        actions.slash = None;
        actions.follow_up = None;
        return Ok(false);
    }
    if let Some(s) = &mut actions.slash {
        if s.selected != selected || s.item != item {
            actions.slash = None;
            return Ok(false);
        }
        s.buffered = s.buffered.or(pressed);
    } else {
        let follow = actions
            .follow_up
            .take()
            .filter(|f| f.selected == selected && f.item == item && frame.game_time <= f.until);
        let Some(ray) = follow.and_then(|f| f.buffered).or(pressed) else {
            actions.follow_up = follow;
            return Ok(false);
        };
        let id = (item & 1023) as u16;
        let mining = world.resource::<sc_world::miner::Profiles>();
        let rules = world.resource::<Rules>();
        if blade && !mining.sufficient(id, level, !rules.survival, rules.mechanics) {
            let level = mining.all().get(&id).map_or(1, |p| p.level);
            melee::insufficient(world, player, u32::from(id), level);
            return Ok(true);
        }
        let moves = world.resource_mut::<Clips>().next();
        let step = follow.map_or(0, |f| f.stage % moves.machete.len());
        let clip = if blade {
            moves.machete[step]
        } else {
            moves.fist
        };
        world
            .run_system_cached_with(begin, (player, entity, clip, step, ray))
            .map_err(|e| e.to_string())??;
    }
    let body = &world
        .get::<PhysicalBody>(entity)
        .ok_or("Missing slash body")?
        .body;
    let feet = Vec3::from_array(body.position);
    let fold = locomotion::crouch_weight(body.crouch);
    let Some(swing) = world.get::<Actions>(entity).and_then(|a| a.slash.as_ref()) else {
        return Ok(true);
    };
    let view = swing.view;
    let dt = frame.dt;
    let next = view.elapsed + dt;
    if next >= view.clip.contact[0] && view.elapsed <= view.clip.contact[1] {
        let sweep = Sweep {
            view,
            before: swing.feet,
            after: feet,
            fold,
            facing: world
                .get::<CharacterValues>(entity)
                .ok_or("Missing slash stance")?
                .yaw,
            dt,
        };
        let terrain = world.resource::<Terrain>();
        let mut contacts = Vec::new();
        for (id, target) in interactions::targets(world, player) {
            if swing.hits.contains(&id)
                || world
                    .get::<Life>(target)
                    .is_some_and(|life| life.health <= 0.)
            {
                continue;
            }
            let Some(body) = world.get::<PhysicalBody>(target) else {
                continue;
            };
            let (min, max) = body.body.bounds();
            let motion = world
                .get::<IntegrationResult>(target)
                .map_or(Vec3::ZERO, |result| {
                    Vec3::from_array(body.body.position) - Vec3::from_array(result.initial)
                });
            let reach = Vec3::splat(1.9 + view.clip.reach + view.clip.radius);
            let start = sweep.before + motion;
            if start.min(feet).cmpgt(max + reach).any() || start.max(feet).cmplt(min - reach).any()
            {
                continue;
            }
            if let Some((time, point, direction)) = sweep.contact(terrain, min, max, motion) {
                contacts.push((time, id, point, direction));
            }
        }
        contacts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let check_weapon = blade && !contacts.is_empty() && !swing.worn;
        if view.elapsed < view.clip.contact[0] {
            let mut actions = world
                .get_mut::<Actions>(entity)
                .ok_or("Missing slash actions")?;
            let miner = actions.combat.as_mut().ok_or("Missing melee statistics")?;
            let pitch = sc_world::combat::float(&mut miner.random, -0.2, 0.2);
            melee::swoosh(world, feet + Vec3::Y, pitch)?;
        }
        for (_, target, point, direction) in contacts {
            if let Some(s) = world
                .get_mut::<Actions>(entity)
                .and_then(|a| a.into_inner().slash.as_mut())
            {
                s.hits.push(target);
            }
            melee::run_action(
                world,
                melee::Request {
                    player,
                    target,
                    point,
                    direction,
                },
                strikes::Policy { friendly_fire },
            )?;
        }
        // All contacts in this sweep use the same blade, even on its last hit.
        if check_weapon {
            let remaining = world
                .get::<Equipment>(entity)
                .and_then(|e| e.inventory.item(usize::from(selected)));
            let mut actions = world
                .get_mut::<Actions>(entity)
                .ok_or("Missing slash actions")?;
            if let Some(value) = remaining.filter(|&v| sc_world::slash::machete(v)) {
                if let Some(s) = &mut actions.slash {
                    s.item = value;
                }
            } else {
                actions.slash = None;
            }
        }
    }
    let mut actions = world
        .get_mut::<Actions>(entity)
        .ok_or("Missing slash actions")?;
    if next >= view.clip.duration {
        actions.follow_up = actions.slash.take().map(|s| FollowUp {
            item: s.item,
            selected: s.selected,
            stage: s.stage + 1,
            buffered: s.buffered,
            until: frame.game_time + 0.25,
        });
    } else if let Some(s) = &mut actions.slash {
        s.feet = feet;
        s.view.elapsed = next;
    }
    Ok(true)
}

type Attacker = (
    &'static mut Actions,
    &'static PhysicalBody,
    &'static CharacterValues,
    &'static Equipment,
    &'static Conditions,
    &'static Metabolism,
);

type Start = (PlayerId, Entity, Clip, usize, ActionRay);

fn begin(
    In((player, entity, clip, step, ray)): In<Start>,
    mut players: Query<Attacker>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    combat: Res<sc_world::combat::Profiles>,
) -> Result<(), String> {
    let (mut actions, body, values, equipment, conditions, metabolism) = players
        .get_mut(entity)
        .map_err(|_| "Missing slash attacker")?;
    let item = equipment
        .inventory
        .item(usize::from(values.selected))
        .unwrap_or(0);
    let id = (item & 1023) as u16;
    actions.miner.cell = None;
    actions.dig_target = None;
    let miner = actions
        .combat
        .get_or_insert_with(|| melee::player_miner(rules.seed, player));
    if miner.attempts != 0
        && frame.game_time - miner.last < f64::from(sc_world::combat::MIN_ATTACK_INTERVAL)
    {
        return Ok(());
    }
    miner.dig_blocked = true;
    let direction = ray.direction();
    let yaw = direction.map_or(values.yaw, |d| (-d.x).atan2(-d.z));
    let pitch = direction
        .map_or(values.pitch, |d| d.y.clamp(-1., 1.).asin())
        .clamp(-0.95, 0.95);
    let strength = conditions
        .level_factors(values, equipment, metabolism, rules.mode)
        .strength;
    let power = combat.block_power(id)
        * catalog.creatures.combat["Player"].power
        * strength
        * sc_world::combat::float(&mut miner.random, 0.8, 1.2);
    miner.attempts += 1;
    miner.last = frame.game_time;
    actions.slash = Some(Swing {
        view: View {
            clip,
            elapsed: 0.,
            yaw,
            pitch,
        },
        power,
        item,
        worn: false,
        selected: values.selected,
        stage: step,
        buffered: None,
        feet: Vec3::from_array(body.body.position),
        hits: Vec::new(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sweep() -> Sweep {
        let clip = Moves::bundled().machete[0];
        Sweep {
            view: View {
                clip,
                elapsed: 0.,
                yaw: 0.,
                pitch: -0.18,
            },
            before: Vec3::new(0.5, 90., 1.45),
            after: Vec3::new(0.5, 90., 1.45),
            fold: 0.,
            facing: 0.,
            dt: clip.contact[0] + clip.contact[1],
        }
    }

    #[test]
    fn moving_target_crosses_blade_between_ticks_but_cover_stops_it() {
        let sweep = sweep();
        let mut terrain = Terrain::new(0, true);
        let min = Vec3::new(0.21, 90., 0.1);
        let max = min + Vec3::new(0.58, 1.2, 0.6);
        assert!(sweep.contact(&terrain, min, max, Vec3::ZERO).is_some());
        let delta = Vec3::X * 5.;
        assert!(
            sweep
                .contact(&terrain, min + delta, max + delta, 2. * delta)
                .is_some()
        );
        for y in 90..92 {
            terrain.edit(IVec3::new(0, y, 0), 3);
        }
        assert!(sweep.contact(&terrain, min, max, Vec3::ZERO).is_none());
    }

    #[test]
    fn crouched_blade_rotates_with_its_wielder() {
        let mut view = sweep().view;
        view.elapsed = view.clip.contact[0].midpoint(view.clip.contact[1]);
        let (hand, tip) = view.blade(Vec3::ZERO, 1., 0.);
        assert!(hand.y < 1.);
        let angle = std::f32::consts::PI;
        view.yaw = angle;
        let (turned, end) = view.blade(Vec3::ZERO, 1., angle);
        let rotation = Quat::from_rotation_y(angle);
        assert!(turned.abs_diff_eq(rotation * hand, 1e-5));
        assert!(end.abs_diff_eq(rotation * tip, 1e-5));
    }

    #[test]
    fn changing_moves_preserves_the_current_swing() {
        let bytes = include_bytes!("../../../../assets/actions/melee.json");
        let mut data: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let current = sweep().view;
        data["machete"][0]["duration"] = 1.0.into();
        let next = Moves::parse(&serde_json::to_vec(&data).unwrap()).unwrap();
        assert_ne!(current.clip, next.machete[0]);
        data["machete"][1]["duration"] = 0.4.into();
        assert!(Moves::parse(&serde_json::to_vec(&data).unwrap()).is_err());
        data["machete"][1]["duration"] = 0.66.into();
        data["fist"]["radius"] = (-1.).into();
        assert!(Moves::parse(&serde_json::to_vec(&data).unwrap()).is_err());
    }
}
