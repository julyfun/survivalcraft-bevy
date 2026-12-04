use super::*;

fn run_sound_interaction(item: u32, value: u32, clip: &str) {
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("interaction-feedback.json"),
            legacy: None,
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    core.simulation.time_mut().calendar.game_time = 100.;
    let (owner, _) = core.join("Owner".into(), None).unwrap();
    let (observer, _) = core.join("Observer".into(), None).unwrap();
    for x in -2..=4 {
        for z in -4..=2 {
            for y in 65..=69 {
                core.edit(IVec3::new(x, y, z), 0);
            }
        }
    }
    let cell = IVec3::new(0, 65, -2);
    core.edit(cell, value);
    let revision = core.chunk_revisions.get(&key(cell)).copied().unwrap_or(0);
    for (id, x) in [(owner, 0.5), (observer, 3.5)] {
        core.simulation
            .configure_player(id, |actor| {
                actor.view.position = [x, 65. + EYE, 0.5];
                actor.body = Some(Body::from_eye(Vec3::from_array(actor.view.position)));
                actor.view.inventory = Inventory::default();
                actor.view.inventory.add_slot(0, item, 2);
                actor.view.selected = 0;
                actor.view.yaw = 0.;
                actor.view.pitch = (-1.35f32).atan2(2.);
                actor.input = Input {
                    active: true,
                    use_item: true,
                    target: Some(crate::protocol::Target {
                        cell: cell.to_array(),
                        value,
                        revision,
                    }),
                    ..Default::default()
                };
            })
            .unwrap();
    }
    let entity = core.player(owner).unwrap().entity;
    let buffer = core.player(owner).unwrap().view.inventory.slots.as_ptr();
    core.events.clear();
    assert!(matches!(
        core.interact_player(owner).unwrap(),
        crate::simulation::player_actions::Feedback::Interacted(true)
    ));
    assert!(
        core.simulation_error.is_none(),
        "{:?}",
        core.simulation_error
    );
    assert_eq!(core.player(owner).unwrap().entity, entity);
    assert_eq!(
        core.player(owner).unwrap().view.inventory.slots.as_ptr(),
        buffer
    );
    assert_eq!(core.player(owner).unwrap().view.inventory.slot(0).count, 1);
    for id in [owner, observer] {
        let sounds = core
            .events
            .iter()
            .filter(|(player, event)| {
                *player == id
                    && matches!(event, ServerMessage::BlastEffect(crate::blast::Effect::Sound {
                directory,..
            }) if directory == clip)
            })
            .count();
        assert_eq!(sounds, 1, "{clip} must be delivered once to player {id}");
    }
}
#[test]
fn resident_match_use_consumes_one_item_and_sends_one_sound_to_owner_and_observer() {
    run_sound_interaction(108, 9, "Audio/Match");
}
#[test]
fn resident_campfire_fuel_consumes_one_item_and_sends_one_sound_to_owner_and_observer() {
    run_sound_interaction(22, 209 | (1 << 14), "Audio/BlockPlaced");
}
