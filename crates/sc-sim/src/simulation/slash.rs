//! Advance the equipped blade during normal movement. Contacts use the same
//! body registry, damage policy and item wear as other melee attacks.
use super::{entities::*, *};
use sc_world::{
    locomotion, raycast,
    slash::{Clip, View},
};

#[derive(Resource)]
pub(super) struct Clips {
    current: Clip,
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    modified: Option<std::time::SystemTime>,
}

impl Default for Clips {
    fn default() -> Self {
        Self {
            current: Clip::parse(include_bytes!("../../../../assets/actions/machete.json"))
                .unwrap_or_else(|e| panic!("{e}")),
            #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
            modified: None,
        }
    }
}

impl Clips {
    // Resolve only on attack edges. An in-flight swing owns a copy of the old clip.
    fn next(&mut self) -> Clip {
        #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
        if let Ok(root) = sc_world::asset_files::find_assets() {
            let path = root.join("actions/machete.json");
            if let Ok(meta) = path.metadata()
                && let Ok(stamp) = meta.modified()
                && self.modified != Some(stamp)
                && meta.len() <= 4096
                && let Ok(bytes) = std::fs::read(path)
            {
                self.modified = Some(stamp);
                match Clip::parse(&bytes) {
                    Ok(clip) => self.current = clip,
                    Err(error) => warn!("Invalid machete clip: {error}"),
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
    feet: Vec3,
    hits: Vec<BodyId>,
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
        const RADIUS: f32 = 0.075;
        let relative = (self.after - self.before - motion).length() / self.dt;
        let steps =
            (((hi - lo) * (14. / (end - start) + relative) / RADIUS).ceil() as u32).clamp(1, 256);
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
            let pad = Vec3::splat(RADIUS);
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
    let item = world
        .get::<Equipment>(entity)
        .and_then(|e| e.inventory.item(usize::from(selected)));
    let actions = world
        .get::<Actions>(entity)
        .ok_or("Missing slash actions")?;
    let active = controller.active(frame.tick)
        && !input.cancel_aim
        && world.get::<Life>(entity).is_some_and(|l| l.health > 0.)
        && !world
            .get::<Conditions>(entity)
            .is_some_and(Conditions::sleep_blocked);
    let blade = item.is_some_and(sc_world::slash::machete);
    let pressed = input.fire_weapon || (input.use_item && input.action_direction.is_some());
    if let Some(s) = &actions.slash {
        if !active || s.selected != selected || Some(s.item) != item {
            world
                .get_mut::<Actions>(entity)
                .ok_or("Missing slash actions")?
                .slash = None;
            return Ok(false);
        }
    } else {
        if !active || !blade || !pressed {
            return Ok(false);
        }
        let id = (item.unwrap_or(0) & 1023) as u16;
        let mining = world.resource::<sc_world::miner::Profiles>();
        let rules = world.resource::<Rules>();
        if !mining.sufficient(id, values.level, !rules.survival, rules.mechanics) {
            let level = mining.all().get(&id).map_or(1, |p| p.level);
            melee::insufficient(world, player, u32::from(id), level);
            return Ok(true);
        }
        let clip = world.resource_mut::<Clips>().next();
        world
            .run_system_cached_with(begin, (player, entity, clip))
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
            let reach = Vec3::splat(2.5);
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
        if view.elapsed < view.clip.contact[0] {
            melee::swoosh(world, feet + Vec3::Y, 0.)?;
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
    }
    let mut actions = world
        .get_mut::<Actions>(entity)
        .ok_or("Missing slash actions")?;
    if next >= view.clip.duration {
        actions.slash = None;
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
    &'static Controller,
);

fn begin(
    In((player, entity, clip)): In<(PlayerId, Entity, Clip)>,
    mut players: Query<Attacker>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    catalog: Res<Catalog>,
    combat: Res<sc_world::combat::Profiles>,
) -> Result<(), String> {
    let (mut actions, body, values, equipment, conditions, metabolism, controller) = players
        .get_mut(entity)
        .map_err(|_| "Missing slash attacker")?;
    let item = equipment
        .inventory
        .item(usize::from(values.selected))
        .ok_or("Missing blade")?;
    let id = (item & 1023) as u16;
    actions.miner.cell = None;
    actions.dig_target = None;
    let miner = actions
        .combat
        .get_or_insert_with(|| melee::player_miner(rules.seed, player));
    if miner.attempts != 0
        && miner.last > 0.
        && frame.game_time - miner.last < f64::from(clip.duration)
    {
        return Ok(());
    }
    miner.dig_blocked = true;
    let direction = controller
        .input
        .action_direction
        .map(Vec3::from_array)
        .and_then(Vec3::try_normalize);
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
        feet: Vec3::from_array(body.body.position),
        hits: Vec::new(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sweep() -> Sweep {
        let clip = Clips::default().current;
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
            dt: clip.duration,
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
        view.elapsed = 0.3;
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
    fn clip_rejects_invalid_windows_and_preserves_current_swing() {
        let bytes = include_str!("../../../../assets/actions/machete.json");
        let current = sweep().view;
        assert!(Clip::parse(bytes.replace("0.20", "0.44").as_bytes()).is_err());
        let next = Clip::parse(bytes.replace("0.64", "0.72").as_bytes()).unwrap();
        assert_ne!(current.clip.duration, next.duration);
    }
}
