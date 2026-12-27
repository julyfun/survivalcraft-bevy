use super::*;
use sc_world::{
    inventory::Slot,
    world_rules::Mode,
};
use serde::Deserialize;

fn fixture() -> (App, Entity, sc_world::terrain::RayHit) {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    actor.view.position = [20., 65. + sc_world::locomotion::EYE, 20.];
    actor.body = Some(sc_world::locomotion::Body::from_eye(Vec3::from_array(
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
        sc_world::terrain::RayHit {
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
fn request(hit: sc_world::terrain::RayHit, item: u32) -> Request {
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
fn bank_placement_copies_program_without_encoding_item_index_as_orientation() {
    let (mut app, entity, hit) = fixture();
    let mut circuit = app.world_mut().resource_mut::<circuits::Runtime>();
    let mut program = vec![0; 256];
    for value in 1..=32 {
        program[0] = value % 16;
        program[1] = value / 16;
        circuit.store_program(program.clone()).unwrap();
    }
    let index = circuit.store_program(program.clone()).unwrap();
    assert_eq!(index, 32);
    let item = 186 | (index << 14);
    slot(&mut app, entity, item);
    assert!(run_action(app.world_mut(), 1, request(hit, item), false).unwrap());
    assert_eq!(app.world().resource::<Terrain>().value(hit.adjacent), 186);
    let mut circuit = app.world_mut().resource_mut::<circuits::Runtime>();
    let cell = hit.adjacent.to_array();
    assert_eq!(circuit.state.programs[&cell], program);
    circuit.state.programs.get_mut(&cell).unwrap()[0] = 15;
    assert_eq!(circuit.item_program(item).unwrap(), program);
}

#[test]
fn seeds_only_plant_on_top_and_logs_align_to_the_clicked_face() {
    let (mut app, entity, mut hit) = fixture();
    app.world_mut().resource_mut::<Terrain>().edit(hit.cell, 2);
    for (kind, plant) in [
        19 | (8 << 14),
        20 | (1 << 14),
        24 | (1 << 14),
        25 | (1 << 14),
        174,
        174,
        204,
        131 | (7 << 14),
    ]
    .into_iter()
    .enumerate()
    {
        let item = 173 | ((kind as u32) << 14);
        slot(&mut app, entity, item);
        for face in [0, 5, 4] {
            hit.face = face;
            hit.adjacent = hit.cell + sc_world::block_updates::NORMALS[face];
            let placed = run(&mut app, request(hit, item));
            assert_eq!(placed.map(|p| p.value), (face == 4).then_some(plant));
            assert_eq!(count(&app, entity), if face == 4 { 1 } else { 2 });
        }
    }
    for log in [9, 10, 11, 255, 262] {
        for (face, axis) in [1, 2, 1, 2, 0, 0].into_iter().enumerate() {
            let placed = sc_world::shapes::placement(log | (3 << 14), 2, face, 0., Vec3::Z);
            assert_eq!(placed, (log | (axis << 14), false));
        }
    }
}

#[test]
fn posted_signs_rotate_in_eighth_turns_and_gravestones_keep_their_variant() {
    use sc_world::shapes::placement;
    for turn in 0..8 {
        let forward =
            Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_4) * Vec3::NEG_Z;
        for sign in [97, 210] {
            let painted = sign | (48 << 14);
            let floor = placement(painted, 2, 4, 0., forward).0;
            assert_eq!(floor, painted | (turn << 14));
            assert_eq!(placement(painted, 2, 5, 0., forward).0, floor | (8 << 14));
        }
    }
    let gravestone = 189 | (5 << 14);
    let turned = gravestone | (8 << 14);
    assert_eq!(placement(gravestone, 2, 4, 0., Vec3::X).0, turned);
    assert_eq!(placement(turned, 2, 4, 0., Vec3::NEG_Z).0, gravestone);
}

#[test]
fn piston_and_dispenser_use_eye_angles_and_keep_item_settings() {
    use std::f32::consts::{FRAC_PI_2, PI};

    let (mut app, entity, hit) = fixture();
    let configured = 237 | ((4 | (7 << 6) | (3 << 9) | (2 << 12)) << 14);
    let item = configured | ((1 | (5 << 3)) << 14);
    for (yaw, pitch, face) in [
        (0., 0., 0),
        (FRAC_PI_2, 0., 1),
        (PI, 0., 2),
        (-FRAC_PI_2, 0., 3),
        (0., -FRAC_PI_2, 4),
        (0., FRAC_PI_2, 5),
        (1.1, 0.4, 1),
        (1.1, -1.0, 4),
    ] {
        let mut values = app.world_mut().get_mut::<CharacterValues>(entity).unwrap();
        values.yaw = yaw;
        values.pitch = pitch;
        slot(&mut app, entity, item);
        let placed = run(&mut app, request(hit, item)).unwrap();
        assert_eq!(placed.destination, hit.adjacent);
        assert_eq!(placed.value, configured | (face << 17));
        let dispenser = 216 | ((24 | 3) << 14);
        slot(&mut app, entity, dispenser);
        let placed = run(&mut app, request(hit, dispenser)).unwrap();
        assert_eq!(placed.value, 216 | ((24 | face) << 14));
    }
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
        &include_bytes!("../../../../tests/fixtures/shapes24/interactions.json.gz")[..],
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
        let hit = sc_world::terrain::RayHit {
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
fn placed_door_opens_and_closes_from_either_half_without_using_an_item() {
    let (mut app, entity, _) = fixture();
    slot(&mut app, entity, 56);
    let floor = IVec3::new(0, 64, 0);
    let bottom = floor + IVec3::Y;
    let top = bottom + IVec3::Y;
    let hit = sc_world::terrain::RayHit {
        cell: floor,
        adjacent: bottom,
        point: bottom.as_vec3() + Vec3::new(0.5, 0., 0.5),
        face: 4,
        box_index: 0,
        distance: 1.,
    };
    assert!(run_action(app.world_mut(), 1, request(hit, 56), false).unwrap());
    assert_eq!(count(&app, entity), 1);

    for (cell, eye, yaw, direction, expected) in [
        (bottom, [0.5, 65.5, 2.5], 0., Vec3::NEG_Z, 56 | (4 << 14)),
        (
            top,
            [2.5, 66.5, 0.5],
            std::f32::consts::FRAC_PI_2,
            Vec3::NEG_X,
            56,
        ),
    ] {
        let world = app.world_mut();
        let terrain = world.resource::<Terrain>();
        let ray = sc_world::raycast::cast(
            terrain,
            Vec3::from_array(eye),
            direction,
            sc_world::raycast::Mode::Interaction,
            5.,
        )
        .unwrap();
        assert_eq!(ray.cell, cell);
        let target = sc_world::protocol::Target {
            cell: cell.to_array(),
            value: terrain.value(cell),
            revision: terrain_changes::chunk_revision(world, sc_world::terrain::key(cell)),
        };
        world
            .get_mut::<PlayerProjection>(entity)
            .unwrap()
            .0
            .position = eye;
        world.get_mut::<CharacterValues>(entity).unwrap().yaw = yaw;
        let mut controller = world.get_mut::<Controller>(entity).unwrap();
        controller.input.target = Some(target);
        controller.input.use_item = true;
        assert!(interactions::run_action(world, 1, false, false).unwrap());
        let terrain = world.resource::<Terrain>();
        assert_eq!(terrain.value(bottom), expected);
        assert_eq!(terrain.value(top), expected);
        assert_eq!(count(&app, entity), 1);
    }
}

#[test]
fn placed_trapdoor_toggles_only_its_own_cell_with_normal_use_input() {
    let (mut app, entity, _) = fixture();
    let floor = IVec3::new(0, 64, 0);
    let cell = floor + IVec3::Y;
    slot(&mut app, entity, 83);
    let hit = sc_world::terrain::RayHit {
        cell: floor,
        adjacent: cell,
        point: cell.as_vec3() + Vec3::new(0.5, 0., 0.5),
        face: 4,
        box_index: 0,
        distance: 1.,
    };
    assert!(run_action(app.world_mut(), 1, request(hit, 83), false).unwrap());
    for (y, expected) in [(65.05, 83 | sc_electric::trapdoor::OPEN), (65.5, 83)] {
        let world = app.world_mut();
        let eye = [0.5, y, 2.5];
        let terrain = world.resource::<Terrain>();
        let ray = sc_world::raycast::cast(
            terrain,
            Vec3::from_array(eye),
            Vec3::NEG_Z,
            sc_world::raycast::Mode::Interaction,
            5.,
        )
        .unwrap();
        assert_eq!(ray.cell, cell);
        let target = sc_world::protocol::Target {
            cell: cell.to_array(),
            value: terrain.value(cell),
            revision: terrain_changes::chunk_revision(world, sc_world::terrain::key(cell)),
        };
        world
            .get_mut::<PlayerProjection>(entity)
            .unwrap()
            .0
            .position = eye;
        world.get_mut::<CharacterValues>(entity).unwrap().yaw = 0.;
        let mut controller = world.get_mut::<Controller>(entity).unwrap();
        controller.input.target = Some(target);
        controller.input.use_item = true;
        assert!(interactions::run_action(world, 1, false, false).unwrap());
        let terrain = world.resource::<Terrain>();
        assert_eq!(terrain.value(cell), expected);
        assert_eq!(terrain.get(cell + IVec3::Y), 0);
        assert_eq!(count(&app, entity), 1);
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
    let peer = player_bounds(Vec3::new(0.5, 65., 1.5), sc_world::locomotion::HEIGHT, 0.2);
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
    slot(&mut app, entity, 3);
    let mut top = request(hit, 3);
    top.hit.adjacent.y = sc_core::WORLD_HEIGHT - 1;
    assert!(run(&mut app, top).is_some());
    for y in [0, sc_core::WORLD_HEIGHT] {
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
    let hit = sc_world::terrain::RayHit {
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

#[test]
fn each_creative_page_supplies_its_listed_values_once() {
    use sc_world::{creative, inventory::{Inventory, SLOTS}};
    let catalog = creative::catalog();
    let mut seen = vec![false; catalog.entries.len()];
    for (category, name) in catalog.categories.iter().enumerate() {
        for page in 0..creative::pages(category) {
            for &slot in creative::page_slots(category, page) {
                let Some(index) = slot.checked_sub(SLOTS) else { continue };
                assert!(!std::mem::replace(&mut seen[index], true));
                let item = &catalog.entries[index];
                assert_eq!(&item.category, name);
                let mut inventory = Inventory::creative();
                assert!(inventory.drag(slot, 0, true));
                assert_eq!(inventory.item(0), Some(item.value));
                if name == "Electrics" {
                    assert!(sc_electric::electricity::supported(item.value), "{}", item.name);
                }
            }
        }
    }
    assert!(seen.into_iter().all(|s| s));
}
