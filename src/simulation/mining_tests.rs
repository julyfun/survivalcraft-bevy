use super::*;
use serde::Deserialize;

fn hit(cell: [i32; 3]) -> crate::terrain::RayHit {
    let cell = IVec3::from_array(cell);
    crate::terrain::RayHit {
        cell,
        adjacent: cell + IVec3::Z,
        face: 0,
        box_index: 0,
        point: cell.as_vec3() + Vec3::splat(0.5),
        distance: 1.,
    }
}
fn run(app: &mut App, hit: crate::terrain::RayHit) -> Option<Effect> {
    app.world_mut().resource_mut::<Target>().0 = Some((1, hit));
    app.world_mut().run_schedule(MiningStep);
    app.world_mut()
        .resource_mut::<Events>()
        .0
        .take()
        .unwrap()
        .unwrap()
}

#[test]
fn ecs_mining_replays_original_desktop_timing_traces_on_the_same_entity() {
    #[derive(Deserialize)]
    struct Sample {
        tick: u64,
        time: f64,
        dt: f32,
        dig: bool,
        poke: bool,
        restart: bool,
        target: [i32; 3],
        phase: f32,
        last_phase: f32,
        progress: f32,
        raw_progress: f32,
        dig_time: f32,
        start: f64,
        last_frame: u64,
        cell: Option<[i32; 3]>,
        result: bool,
        created_counts: Vec<usize>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        mode: String,
        touch: bool,
        initial_value: u16,
        initial_tool: u16,
        creative_time: f32,
        strength: f32,
        frames: Vec<Sample>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../../tests/fixtures/miner24/reference.json.gz")[..],
    ))
    .unwrap();
    let mut count = 0;
    let mut frames = 0;
    let mut taps = 0;
    let mut breaks = 0;
    // Desktop authority currently uses creative mouse digging; touch is deferred.
    for case in source.cases.into_iter().filter(|case| !case.touch) {
        let (mut app, mut actor) = crate::simulation::tests::fixture();
        app.world_mut()
            .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
        actor.view.level = 20.;
        actor
            .view
            .inventory
            .slots
            .fill(crate::inventory::Slot::default());
        if case.initial_tool != 0 {
            assert!(
                actor
                    .view
                    .inventory
                    .add_slot(0, u32::from(case.initial_tool), 1)
            );
        }
        let mut metabolism = crate::metabolism::State::new(0.9, 42, 1.);
        let mut factors = crate::level::calculate(Default::default());
        factors.strength = case.strength;
        metabolism.factors = Some(factors);
        actor.metabolism = Some(metabolism);
        let entity = spawn_player(app.world_mut(), actor, true).unwrap();
        let inventory = app
            .world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slots
            .as_ptr();
        let creative = case.mode == "Creative";
        let mode = crate::world_rules::Mode::parse(&case.mode).unwrap() as u8;
        app.world_mut().insert_resource(Rules {
            survival: !creative,
            mode,
            ..Default::default()
        });
        for sample in case.frames {
            app.world_mut().insert_resource(Frame {
                tick: sample.tick,
                age: sample.time,
                game_time: sample.time,
                dt: sample.dt,
            });
            {
                let mut actions = app.world_mut().get_mut::<Actions>(entity).unwrap();
                actions
                    .miner
                    .update(sample.dt, sample.tick, creative, case.creative_time);
                if sample.poke {
                    actions.miner.poke(sample.restart);
                }
            }
            let effect = if sample.dig {
                app.world_mut().resource_mut::<Terrain>().edit(
                    IVec3::from_array(sample.target),
                    u32::from(case.initial_value),
                );
                run(&mut app, hit(sample.target))
            } else {
                None
            };
            let tap = matches!(effect, Some(Effect::Tap { .. }));
            let broken = matches!(effect, Some(Effect::Break { .. }));
            assert_eq!(broken, sample.result, "{} tick {}", case.name, sample.tick);
            assert_eq!(
                tap,
                sample.created_counts == [17],
                "{} tick {}",
                case.name,
                sample.tick
            );
            let state = &app.world().get::<Actions>(entity).unwrap().miner;
            assert_eq!(
                (
                    state.phase,
                    state.last_phase,
                    state.visible_progress(),
                    state.progress
                ),
                (
                    sample.phase,
                    sample.last_phase,
                    sample.progress,
                    sample.raw_progress
                ),
                "{} tick {}",
                case.name,
                sample.tick
            );
            assert_eq!(
                (
                    state.visible_time(sample.time),
                    state.start,
                    state.last_frame,
                    state.cell
                ),
                (
                    sample.dig_time,
                    sample.start,
                    sample.last_frame,
                    sample.cell
                ),
                "{} tick {}",
                case.name,
                sample.tick
            );
            assert_eq!(app.world().resource::<Identities>().players[&1], entity);
            assert_eq!(
                app.world()
                    .get::<Equipment>(entity)
                    .unwrap()
                    .inventory
                    .slots
                    .as_ptr(),
                inventory
            );
            frames += 1;
            taps += usize::from(tap);
            breaks += usize::from(broken);
        }
        count += 1;
    }
    assert_eq!(count, 17);
    assert!(frames > 1000 && taps > 0 && breaks > 0);
}

#[test]
fn ecs_mining_uses_component_level_and_rules_and_preserves_partial_wire_faces() {
    let (mut app, mut actor) = crate::simulation::tests::fixture();
    app.world_mut()
        .insert_resource(Catalog::load(std::path::Path::new("assets")).unwrap());
    actor.view.level = 1.;
    actor
        .view
        .inventory
        .slots
        .fill(crate::inventory::Slot::default());
    assert!(actor.view.inventory.add_slot(0, 38, 1));
    // Mods can impose a minimum level above the original catalog's level one.
    app.world_mut().insert_resource(
        crate::miner::Profiles::from_json(
            &serde_json::json!({"blocks":[
                {"id":0,"method":0,"resilience":1,"power":[1,1,1],"level":1},
                {"id":38,"method":0,"resilience":1,"power":[1.5,13,1.5],"level":10}
            ]})
            .to_string(),
        )
        .unwrap(),
    );
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut()
        .get_mut::<PlayerProjection>(entity)
        .unwrap()
        .0
        .level = 99.;
    let cell = [0, 65, 0];
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(IVec3::from_array(cell), 15);
    app.world_mut().resource_mut::<Frame>().game_time = 10000.;
    let reset = |app: &mut App| {
        app.world_mut().get_mut::<Actions>(entity).unwrap().miner = crate::miner::State {
            phase: 0.6,
            last_phase: 0.4,
            cell: Some(cell),
            ..Default::default()
        };
    };
    reset(&mut app);
    assert!(matches!(run(&mut app, hit(cell)), Some(Effect::Tap { .. })));
    assert_eq!(
        app.world().get::<Actions>(entity).unwrap().miner.progress,
        0.
    );
    app.world_mut().resource_mut::<Rules>().mechanics = false;
    reset(&mut app);
    assert!(matches!(
        run(&mut app, hit(cell)),
        Some(Effect::Break { .. })
    ));

    app.world_mut()
        .get_mut::<Equipment>(entity)
        .unwrap()
        .inventory
        .slots
        .fill(crate::inventory::Slot::default());
    app.world_mut().resource_mut::<Rules>().mode = crate::world_rules::Mode::Adventure as u8;
    reset(&mut app);
    assert!(matches!(run(&mut app, hit(cell)), Some(Effect::Tap { .. })));
    app.world_mut().resource_mut::<Rules>().survival = false;
    let value = 133 | (3 << 14);
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(IVec3::from_array(cell), value);
    reset(&mut app);
    let Some(Effect::Break { replacement, .. }) = run(&mut app, hit(cell)) else {
        panic!("creative wire did not break")
    };
    assert_eq!(replacement, 133 | (2 << 14));
}
