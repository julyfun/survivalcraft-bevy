//! Device-independent capacity preference; shared authority owns hidden-slot drops and selection.
use crate::{authority::Core, hotbar::MIN_VISIBLE};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn set_hotbar_visible(&mut self, id: u64, count: u8) -> Result<(), String> {
        if !(MIN_VISIBLE..=10).contains(&count) || (self.config.survival && count != MIN_VISIBLE) {
            return Err("Invalid hotbar capacity for this game mode".into());
        }
        let actor = self.players.get_mut(&id).ok_or("Unknown player")?;
        let before = actor.view.inventory.visible;
        let mut selected = i32::from(actor.view.selected);
        let drops = actor
            .view
            .inventory
            .set_visible(i32::from(count), &mut selected, true);
        actor.view.selected = selected as u8;
        actor.input.selected = actor.view.selected;
        let feet = actor.body.as_ref().map_or(
            Vec3::from_array(actor.view.position) - Vec3::Y * crate::locomotion::EYE,
            |b| Vec3::from_array(b.position),
        );
        let position = (feet + Vec3::Y * 0.5).to_array();
        let velocity = crate::hotbar::forward(actor.view.yaw);
        for drop in drops {
            self.pickables.add(
                drop.value,
                drop.count,
                position,
                Some(velocity),
                None,
                self.elapsed,
            );
        }
        self.save_requested |= before != count;
        Ok(())
    }
    pub(crate) fn adopt_hotbar(&mut self, id: u64) -> Result<(), String> {
        let count = if self.config.survival {
            MIN_VISIBLE
        } else {
            self.players[&id]
                .view
                .inventory
                .visible
                .clamp(MIN_VISIBLE, 10)
        };
        self.set_hotbar_visible(id, count)
    }
}
