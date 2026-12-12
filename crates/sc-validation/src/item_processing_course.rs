//! Fresh private initial state. Runtime loading is performed only through the
//! ordinary inventory intents and the authoritative ServerApp.
use sc_sim::authority::Core;
use sc_world::inventory::Inventory;
pub fn prepare_editor(core: &mut Core) -> Result<(), String> {
    prepare(core)?;
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            actor.view.inventory.remove_slot(3, 1);
            assert!(
                actor
                    .view
                    .inventory
                    .add_slot(3, sc_world::item_damage::set(200, 19), 1)
            );
            actor.view.selected = 3;
        })?;
    }
    core.save()
}
pub fn prepare(core: &mut Core) -> Result<(), String> {
    crate::sleep_course::prepare(core, crate::sleep_course::Kind::Manual)?;
    core.simulation.clear_furnaces();
    core.simulation.clear_chests();
    core.edit(bevy::math::IVec3::new(3, 65, 0), 0);
    core.edit(bevy::math::IVec3::new(4, 65, 0), 0);
    let course_survival = core.simulation.survival();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            let mut bag = if course_survival {
                Inventory::default()
            } else {
                Inventory::creative()
            };
            bag.visible = 7;
            for (i, value, count) in [
                (0, 192, 5),
                (1, sc_world::item_damage::set(191, 37), 1),
                (2, 192 | (5 << 14), 5),
                (3, sc_world::item_damage::set(200 | (15 << 14), 19), 1),
                (4, 109, 5),
                (5, 205, 5),
                (6, sc_world::item_damage::set(212 | (4 << 14), 23), 1),
                (10, 214 | (1 << 14), 5),
            ] {
                assert!(bag.add_slot(i, value, count));
            }
            actor.view.inventory = bag;
            actor.view.selected = 1;
            actor.view.health = 1.;
            actor.fatigue = Some(sc_world::sleep::Fatigue::new(1.));
        })?;
    }
    core.save()
}
