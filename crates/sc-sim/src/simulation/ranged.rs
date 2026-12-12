//! Projectile impacts on resident actors and the shared strike and effect systems.
use super::{entities::*, *};
use sc_world::protocol::ServerMessage;

pub struct Hit {
    pub target: BodyId,
    pub owner: BodyId,
    pub point: Vec3,
    pub direction: Vec3,
    pub power: f32,
}

pub(super) fn attack(world: &mut World, hit: Hit, policy: strikes::Policy) -> Result<(), String> {
    let identities = world.resource::<Identities>();
    let entity = match hit.owner {
        BodyId::Player(id) => identities.players.get(&id),
        BodyId::Creature(id) => identities.creatures.get(&id),
    };
    let Some(&entity) = entity else { return Ok(()) };
    let Some(physical) = world.get::<PhysicalBody>(entity) else {
        return Ok(());
    };
    if world.get::<BodyPending>(entity).is_some() {
        return Ok(());
    }
    let body = &physical.body;
    let (name, profile_name) = match hit.owner {
        BodyId::Player(_) => {
            let Some(identity) = world.get::<Identity>(entity) else {
                return Ok(());
            };
            (identity.name.clone(), "Player")
        }
        BodyId::Creature(_) => {
            let Some(creature) = world.get::<CreatureIdentity>(entity) else {
                return Ok(());
            };
            (creature.model.clone(), creature.model.as_str())
        }
    };
    let profile = world
        .resource::<sc_world::combat::Profiles>()
        .data()
        .profiles
        .get(profile_name)
        .ok_or_else(|| format!("Unknown combat source {profile_name}"))?;
    let source = strikes::Source {
        id: hit.owner,
        mass: body.profile.mass,
        name,
        verbs: profile.verbs.clone(),
    };
    let (min, max) = body.bounds();
    let center = (min + max) / 2.;
    let impact = strikes::Impact {
        source: hit.owner,
        target: hit.target,
        source_position: Vec3::from_array(body.position),
        source_velocity: Vec3::from_array(body.velocity),
        point: hit.point,
        direction: hit.direction,
    };
    let player = match hit.owner {
        BodyId::Player(id) => Some(id),
        BodyId::Creature(_) => None,
    };
    // A fast projectile collision counts even if friendly fire blocks damage.
    if player.is_some()
        && let Some(mut actions) = world.get_mut::<Actions>(entity)
    {
        actions.ranged.get_or_insert_default().hits += 1;
    }
    world.insert_resource(policy);
    let result = strikes::apply(
        world,
        strikes::Request {
            target: hit.target,
            source: Some(source),
            power: hit.power,
            direction: hit.direction,
            melee: false,
            experience: player.is_some(),
        },
    );
    world
        .resource_mut::<residents::Registry>()
        .0
        .sort_unstable();
    let Some(mut report) = result? else {
        return Ok(());
    };
    strikes::publish_report(world, &mut report)?;
    if report.blocked {
        if let Some(player) = player {
            world.resource_mut::<effects::Outbox>().0.push((
                player,
                ServerMessage::WeaponNotice(sc_world::weapon_aim::Notice::PvpDisabled),
            ));
        }
        return Ok(());
    }
    strikes::publish_impact(world, impact, &report)?;
    if report.outcome.killed && player.is_some() {
        world
            .get_mut::<Actions>(entity)
            .ok_or("Ranged attacker statistics are missing")?
            .ranged
            .get_or_insert_default()
            .kills += 1;
        strikes::publish_kill(world, hit.target, center, report)?;
    }
    world.resource_mut::<SaveRequest>().record(true);
    Ok(())
}
