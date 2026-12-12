//! Private initial scene only; all later transfers use the ordinary authority.
use sc_sim::authority::Core;
use sc_world::inventory::Inventory;
pub fn prepare(core: &mut Core) -> Result<(), String> {
    crate::sleep_course::prepare(core, crate::sleep_course::Kind::Manual)?;
    let course_survival = core.simulation.survival();
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |actor| {
            let mut bag = if course_survival {
                Inventory::default()
            } else {
                Inventory::creative()
            };
            bag.visible = 7;
            for (index, value, count) in [(0, 9, 5), (1, 3, 2), (2, 9, 39)] {
                assert!(bag.add_slot(index, value, count));
            }
            actor.view.inventory = bag;
            actor.view.selected = 0;
        })?;
    }
    core.save()
}
