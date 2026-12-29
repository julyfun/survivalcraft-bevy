//! Body temperature, wetness, damage and notices share authoritative state.
use super::{entities::*, physiology::Events, *};
use sc_world::{
    protocol::ServerMessage,
    thermal,
    vitals,
};

pub(super) fn delayed_notices(
    frame: Res<Frame>,
    mut players: Query<(&Identity, &mut Conditions), With<Simulated>>,
    mut events: ResMut<Events>,
) {
    let mut notices = Vec::new();
    for (identity, mut conditions) in &mut players {
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        for effect in conditions
            .vitals
            .delayed(frame.tick as f64 / sc_world::protocol::HZ)
        {
            if let vitals::Effect::Message {
                text,
                blinking,
                notify,
            } = effect
            {
                notices.push((
                    id,
                    ServerMessage::VitalNotice {
                        text,
                        blinking,
                        notify,
                    },
                ));
            }
        }
    }
    // Sorting by player preserves callback order within each player's queue.
    notices.sort_by_key(|(id, _)| *id);
    events.notices.extend(notices);
}

type PlayerData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static mut Life,
    &'static CharacterValues,
    &'static mut Conditions,
    &'static Equipment,
    &'static mut PlayerProjection,
    Option<&'static BodyPending>,
);
pub(super) fn update(
    terrain: Res<Terrain>,
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<PlayerData, With<Simulated>>,
    mut events: ResMut<Events>,
) {
    let mut ordered: Vec<_> = players
        .iter()
        .map(|(entity, identity, ..)| (identity.id, entity))
        .collect();
    ordered.sort_by_key(|(id, _)| *id);
    for (_, entity) in ordered {
        let Ok((
            _,
            identity,
            body,
            mut life,
            values,
            mut conditions,
            equipment,
            mut projection,
            pending,
        )) = players.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        let conditions = &mut *conditions;
        let mut effects = Vec::new();
        if life.health > 0. {
            let point = (Vec3::from_array(body.body.position) + 0.1 * Vec3::Y)
                .floor()
                .as_ivec3();
            let world = sc_world::thermal::TerrainWorld {
                world: &terrain,
                time: frame.age,
            };
            let query =
                sc_core::periodic(frame.age, frame.dt, 1., (id % 1000) as f64 / 1000.).then(|| {
                    thermal::calculate(
                        &world,
                        point,
                        12.,
                        conditions.vitals.insulation(&equipment.clothes, rules.mode),
                    )
                });
            effects.extend(conditions.vitals.update_temperature(
                vitals::Temperature {
                    time: frame.age,
                    dt: frame.dt,
                    mode: rules.mode,
                    mechanics: rules.mechanics,
                },
                &equipment.clothes,
                query.as_ref(),
            ));
            let (kind, rain, limit) = vitals::precipitation(&world, point);
            let immersion = if pending.is_some() {
                0.
            } else {
                body.body.immersion_factor
            };
            let water = pending.is_none()
                && body
                    .body
                    .immersion_fluid
                    .is_some_and(|value| thermal::properties(u32::from(value)).water);
            conditions.vitals.update_wetness(vitals::Wetness {
                time: frame.tick as f64 / sc_world::protocol::HZ,
                dt: frame.dt,
                immersion,
                water,
                rain: if kind == 0 { rain } else { 0. },
                exposed: point.y >= limit,
                mode: rules.mode,
                mechanics: rules.mechanics,
            });
        }
        for effect in effects {
            match effect {
                vitals::Effect::Message {
                    text,
                    blinking,
                    notify,
                } => events.notices.push((
                    id,
                    ServerMessage::VitalNotice {
                        text,
                        blinking,
                        notify,
                    },
                )),
                vitals::Effect::Injury { amount, cause } => {
                    let life = &mut *life;
                    life.state.get_or_insert_with(Default::default).injure(
                        &mut life.health,
                        amount,
                        life::invulnerable(identity.id, rules.survival),
                        false,
                        cause,
                    );
                }
                vitals::Effect::Flash => {
                    conditions.vitals.flash_serial = conditions.vitals.flash_serial.wrapping_add(1)
                }
                vitals::Effect::Moan => {
                    let (last, random) = conditions
                        .vital_sounds
                        .get_or_insert_with(|| (-1000., sc_core::noise::Random::new(id as u32)));
                    if frame.age > *last + 1. {
                        *last = frame.age;
                        events.blasts.push(sc_world::blast::Effect::Sound {
                            directory: sc_world::player_profile::voice(values.female).moan.into(),
                            pitch: -0.1 + 0.2 * random.unit(),
                            position: body.body.position,
                            minimum: 4.,
                        });
                    }
                }
            }
        }
        projection.0.vitals = (&conditions.vitals).into();
    }
}
