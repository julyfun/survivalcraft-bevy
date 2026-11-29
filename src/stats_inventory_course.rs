//! Private initial scene only; all later transfers use the ordinary authority.
use crate::{authority::Core, inventory::Inventory};
pub fn prepare(core: &mut Core) -> Result<(), String> {
    crate::sleep_course::prepare(core, crate::sleep_course::Kind::Manual)?;
    for actor in core.players.values_mut() {
        let mut bag = if core.config.survival {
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
    }
    core.save()
}
