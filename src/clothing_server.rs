//! Server-owned clothing transfers, update and armor entry point.
use crate::{
    authority::Core,
    clothing::{self, Effect, State},
    inventory::{Inventory, Slot},
    protocol::ServerMessage,
};
use bevy::math::Vec3;
#[allow(clippy::too_many_arguments)] // Observed source and target are protocol invariants.
pub fn transfer(
    state: &mut State,
    bag: &mut Inventory,
    from: usize,
    to: usize,
    source: Slot,
    target: Slot,
    single: bool,
    split: bool,
) -> bool {
    let gear = |i: usize| (clothing::FIRST..clothing::FIRST + 4).contains(&i);
    let valid = |i: usize| i < 26 || gear(i);
    let slot = |i: usize| {
        if i < 26 {
            bag.slot(i)
        } else {
            state.slot(i - clothing::FIRST)
        }
    };
    if !valid(from)
        || !valid(to)
        || from == to
        || (!gear(from) && !gear(to))
        || slot(from) != source
        || slot(to) != target
    {
        return false;
    }
    if gear(to) && !split && state.can_wear(source.value) {
        // Original split-click movement does not run ProcessSlotItems; drag/drop does.
        let removed = if gear(from) {
            state.remove(from - clothing::FIRST, 1)
        } else {
            bag.remove_slot(from, 1)
        };
        if removed != 1 {
            return false;
        }
        state.process_clothing(source.value, removed);
        return true;
    }
    let count = source.count.min(if single { 1 } else { u32::MAX });
    let cap = if gear(to) {
        0
    } else {
        bag.capacity(to, source.value)
    };
    if (target.count == 0 || target.value == source.value) && target.count < cap {
        let n = count.min(cap - target.count);
        if n == 0 {
            return false;
        }
        let removed = if gear(from) {
            state.remove(from - clothing::FIRST, n)
        } else {
            bag.remove_slot(from, n)
        };
        if !gear(to) {
            bag.add_slot(to, source.value, removed);
        }
        return true;
    }
    // HandleDragDrop also swaps empty sources. Dragging an empty bag slot onto
    // clothing therefore takes off its outer layer; HandleMoveItem never swaps.
    let reverse_cap = if gear(from) {
        0
    } else {
        bag.capacity(from, target.value)
    };
    if !split && cap >= count && reverse_cap >= target.count && source.count == count {
        let removed_target = if gear(to) {
            state.remove(to - clothing::FIRST, target.count)
        } else {
            bag.remove_slot(to, target.count)
        };
        let removed_source = if gear(from) {
            state.remove(from - clothing::FIRST, count)
        } else {
            bag.remove_slot(from, count)
        };
        if !gear(to) {
            bag.add_slot(to, source.value, removed_source);
        }
        if !gear(from) {
            bag.add_slot(from, target.value, removed_target);
        }
        return true;
    }
    false
}
impl Core {
    pub(crate) fn clothing_effects(&mut self, id: u64, position: Vec3, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Drop(value) => {
                    self.pickables
                        .add(value, 1, position.to_array(), None, None, self.elapsed);
                }
                Effect::Message(text) => self.events.push((id, ServerMessage::Notification(text))),
                Effect::Sound { directory, pitch } => {
                    self.emit_blast(crate::blast::Effect::Sound {
                        directory,
                        pitch,
                        position: position.to_array(),
                        minimum: 4.,
                    })
                }
                Effect::Debris => {
                    self.blast.unsupported.insert("ClothingBreakDebris".into());
                }
            }
        }
    }
    pub(crate) fn update_clothing(&mut self) {
        let dt = self.sim_dt;
        let mechanics = self.mechanics();
        let ids: Vec<_> = self.connected.iter().copied().collect();
        for id in ids {
            let a = self.players.get_mut(&id).unwrap();
            let state = a.clothing.as_mut().expect("clothing initialized");
            let effects = state.update(
                self.elapsed,
                dt,
                a.view.level,
                !self.config.survival,
                mechanics,
                a.clothing_motion,
                a.vitals.wetness,
            );
            a.view.clothes = (&*state).into();
            let position = a.body.as_ref().map_or(
                Vec3::from_array(a.view.position) - Vec3::Y * crate::locomotion::EYE,
                |b| Vec3::from_array(b.position),
            );
            self.clothing_effects(id, position, effects);
        }
    }
    pub(crate) fn armor_power(&mut self, id: u64, power: f32) -> f32 {
        let a = self.players.get_mut(&id).unwrap();
        let state = a.clothing.as_mut().expect("clothing initialized");
        let (power, effects) = state.armor(power, !self.config.survival);
        a.view.clothes = (&*state).into();
        self.blast.clothing_random.insert(id, state.random.clone());
        let position = a.body.as_ref().map_or(
            Vec3::from_array(a.view.position) - Vec3::Y * crate::locomotion::EYE,
            |b| Vec3::from_array(b.position),
        );
        self.clothing_effects(id, position, effects);
        power
    }
}
