use super::*;
use crate::{inventory::Slot, world_rules::Mode};
use serde::Deserialize;

fn fixture() -> (App, Entity, crate::terrain::RayHit) {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    actor.view.position = [20., 65. + crate::locomotion::EYE, 20.];
    actor.body = Some(crate::locomotion::Body::from_eye(Vec3::from_array(
        actor.view.position,
    )));
    actor.view.inventory.slots.fill(Slot::default());
    actor.view.inventory.slots[0] = Slot { value: 3, count: 2 };
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    let cell = IVec3::new(0, 65, 0);
    app.world_mut().resource_mut::<Terrain>().edit(cell, 3);
    (
        app,
        entity,
        crate::terrain::RayHit {
            cell,
            adjacent: cell + IVec3::Z,
            point: cell.as_vec3() + Vec3::splat(0.5),
            face: 0,
            box_index: 0,
            distance: 1.,
        },
    )
}
fn slot(app: &mut App, entity: Entity, item: u32) {
    app.world_mut()
        .get_mut::<Equipment>(entity)
        .unwrap()
        .inventory
        .slots[0] = Slot {
        value: item,
        count: 2,
    };
}
fn run(app: &mut App, request: Request) -> Option<Effect> {
    app.world_mut().resource_mut::<Target>().0 = Some((1, request));
    app.world_mut().run_schedule(PlacementStep);
    app.world_mut()
        .resource_mut::<Events>()
        .0
        .take()
        .unwrap()
        .unwrap()
}
fn request(hit: crate::terrain::RayHit, item: u32) -> Request {
    Request {
        hit,
        direction: Vec3::NEG_Z,
        item,
        peers: Vec::new(),
    }
}
fn count(app: &App, entity: Entity) -> u32 {
    app.world()
        .get::<Equipment>(entity)
        .unwrap()
        .inventory
        .slots[0]
        .count
}

#[test]
fn ecs_placement_replays_all_original_slab_and_stair_placements_without_replacing_inventory() {
    #[derive(Deserialize)]
    struct Sample {
        item: u32,
        target: u32,
        face: usize,
        height: f32,
        forward: [f32; 3],
        value: u32,
        merge: bool,
    }
    #[derive(Deserialize)]
    struct Reference {
        placements: Vec<Sample>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/shapes24/interactions.json.gz")[..],
    ))
    .unwrap();
    assert_eq!(source.placements.len(), 14580);
    let (mut app, entity, base) = fixture();
    *app.world_mut().resource_mut::<Rules>() = Rules {
        survival: false,
        mode: Mode::Creative as u8,
        ..Default::default()
    };
    let pointer = app
        .world()
        .get::<Equipment>(entity)
        .unwrap()
        .inventory
        .slots
        .as_ptr();
    let offsets = [
        IVec3::Z,
        IVec3::X,
        IVec3::NEG_Z,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
    ];
    for sample in source.placements {
        slot(&mut app, entity, sample.item);
        app.world_mut()
            .resource_mut::<Terrain>()
            .edit(base.cell, sample.target);
        let hit = crate::terrain::RayHit {
            face: sample.face,
            adjacent: base.cell + offsets[sample.face],
            point: base.cell.as_vec3() + Vec3::new(0.5, sample.height, 0.5),
            ..base
        };
        let effect = run(
            &mut app,
            Request {
                hit,
                item: sample.item,
                direction: Vec3::from_array(sample.forward),
                peers: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(
            (effect.value, effect.destination),
            (
                sample.value,
                if sample.merge { hit.cell } else { hit.adjacent }
            )
        );
        assert_eq!(count(&app, entity), 2);
        assert_eq!(
            app.world()
                .get::<Equipment>(entity)
                .unwrap()
                .inventory
                .slots
                .as_ptr(),
            pointer
        );
        assert_eq!(app.world().resource::<Identities>().players[&1], entity);
    }
}

#[test]
fn ecs_placement_checks_real_shape_boxes_for_self_and_peers_before_consuming_a_stack() {
    let (mut app, entity, hit) = fixture();
    app.world_mut()
        .get_mut::<PhysicalBody>(entity)
        .unwrap()
        .body
        .position = [0.5, 65., 1.5];
    app.world_mut()
        .get_mut::<PlayerProjection>(entity)
        .unwrap()
        .0
        .position = [100., 100., 100.];
    assert!(run(&mut app, request(hit, 3)).is_none());
    assert_eq!(count(&app, entity), 2);
    slot(&mut app, entity, 59);
    app.world_mut().resource_mut::<Terrain>().collidable[59] = true;
    assert_eq!(run(&mut app, request(hit, 59)).unwrap().value, 59);
    assert_eq!(count(&app, entity), 1);
    app.world_mut()
        .get_mut::<PhysicalBody>(entity)
        .unwrap()
        .body
        .position = [20., 65., 20.];
    let peer = player_bounds(Vec3::new(0.5, 65., 1.5), crate::locomotion::HEIGHT, 0.2);
    slot(&mut app, entity, 3);
    let mut blocked = request(hit, 3);
    blocked.peers.push(peer);
    assert!(run(&mut app, blocked).is_none());
    assert_eq!(count(&app, entity), 2);
    slot(&mut app, entity, 59);
    let mut thin = request(hit, 59);
    thin.peers.push(peer);
    assert!(run(&mut app, thin).is_some());
    assert_eq!(count(&app, entity), 1);
    assert_eq!(app.world().resource::<Terrain>().value(hit.adjacent), 0);
}

#[test]
fn ecs_placement_keeps_mode_support_thresholds_height_and_item_guards() {
    let (mut app, entity, hit) = fixture();
    for mode in Mode::ALL {
        slot(&mut app, entity, 3);
        *app.world_mut().resource_mut::<Rules>() = Rules {
            mode: mode as u8,
            survival: mode != Mode::Creative,
            ..Default::default()
        };
        assert_eq!(
            run(&mut app, request(hit, 3)).is_some(),
            mode <= Mode::Survival
        );
        assert_eq!(
            count(&app, entity),
            if mode == Mode::Creative || mode > Mode::Survival {
                2
            } else {
                1
            }
        );
    }
    *app.world_mut().resource_mut::<Rules>() = Rules {
        mode: Mode::Challenging as u8,
        ..Default::default()
    };
    for (kind, accepted) in [
        (0, false),
        (1, true),
        (2, true),
        (3, false),
        (4, true),
        (5, true),
    ] {
        slot(&mut app, entity, 3);
        {
            let mut physical = app.world_mut().get_mut::<PhysicalBody>(entity).unwrap();
            let body = &mut physical.body;
            body.standing = (kind == 1).then_some(2);
            body.standing_body = (kind == 2).then_some(BodyId::Creature(9));
            body.immersion_factor = match kind {
                3 => 0.01,
                4 => 0.0101,
                _ => 0.,
            };
            body.motion.ladder = (kind == 5).then_some(59);
        }
        assert_eq!(run(&mut app, request(hit, 3)).is_some(), accepted);
        assert_eq!(count(&app, entity), if accepted { 1 } else { 2 });
    }
    app.world_mut().entity_mut(entity).insert(BodyPending);
    slot(&mut app, entity, 3);
    assert!(run(&mut app, request(hit, 3)).is_none());
    app.world_mut().resource_mut::<Rules>().mode = Mode::Survival as u8;
    assert!(run(&mut app, request(hit, 3)).is_some());
    for y in [0, 255] {
        slot(&mut app, entity, 3);
        let mut invalid = request(hit, 3);
        invalid.hit.adjacent.y = y;
        assert!(run(&mut app, invalid).is_none());
        assert_eq!(count(&app, entity), 2);
    }
    app.world_mut()
        .resource_mut::<Catalog>()
        .blocks
        .get_mut(&3)
        .unwrap()
        .placeable = false;
    assert!(run(&mut app, request(hit, 3)).is_none());
    assert_eq!(count(&app, entity), 2);
    app.world_mut()
        .resource_mut::<Catalog>()
        .blocks
        .get_mut(&3)
        .unwrap()
        .placeable = true;
    app.world_mut()
        .get_mut::<Equipment>(entity)
        .unwrap()
        .inventory
        .slots[0]
        .count = 0;
    assert!(run(&mut app, request(hit, 3)).is_none());
}

#[test]
fn ecs_placement_immediately_schedules_unsupported_sand() {
    let (mut app, player, hit) = fixture();
    let target = hit.adjacent + 5 * IVec3::Y;
    let hit = crate::terrain::RayHit {
        cell: target - IVec3::Z,
        adjacent: target,
        ..hit
    };
    app.world_mut().resource_mut::<Terrain>().edit(hit.cell, 3);
    slot(&mut app, player, 7);
    assert!(run_action(app.world_mut(), 1, request(hit, 7), true).unwrap());
    assert_eq!(app.world().resource::<Terrain>().value(target), 7);
    app.world_mut().run_schedule(moving::MovingStep);
    assert_eq!(app.world().resource::<Terrain>().value(target), 0);
}
