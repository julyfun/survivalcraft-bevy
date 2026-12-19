//! Original terrain bucket transitions. Inventory layout is owned by the authority.
use crate::catalog::Catalog;
use crate::{
    craft::Inventory,
    raycast,
    spread::Spread,
    terrain::{RayHit, Terrain},
};
#[derive(Debug)]
pub struct Outcome {
    pub handled: bool,
    pub changed: bool,
}
pub struct Request<'a> {
    pub slot: usize,
    pub item: u32,
    pub gather: Option<&'a RayHit>,
    pub interaction: Option<&'a RayHit>,
    pub body_gather: bool,
    pub body_interaction: bool,
}
pub fn replace_active(inventory: &mut Inventory, slot: usize, old: u32, next: u32) -> bool {
    if inventory.item(slot) != Some(old) || (!inventory.creative && inventory.slot(slot).count != 1)
    {
        return false;
    }
    inventory.remove_slot(slot, inventory.slot(slot).count);
    inventory.add_slot(slot, next, 1)
}
pub fn apply(
    world: &mut Terrain,
    catalog: &Catalog,
    state: &mut Spread,
    inventory: &mut Inventory,
    request: Request<'_>,
) -> Outcome {
    let Request {
        slot,
        item,
        gather,
        interaction,
        body_gather,
        body_interaction,
    } = request;
    let id = item & 1023;
    let mut out = Outcome {
        handled: false,
        changed: false,
    };
    if id == 90 {
        if body_gather {
            out.handled = true;
            return out;
        }
        if let Some(hit) = gather
            && let Some(filled) = raycast::source(world.value(hit.cell))
            && replace_active(inventory, slot, item, (item & !1023) | u32::from(filled))
        {
            state.destroy(world, catalog, hit.cell, 0);
            out.handled = true;
            out.changed = true;
        }
    } else if matches!(id, 91 | 93)
        && !body_interaction
        && let Some(hit) = interaction
    {
        let destination = hit.adjacent;
        if (1..sc_core::WORLD_HEIGHT).contains(&destination.y) && inventory.item(slot) == Some(item)
        {
            state.destroy(world, catalog, destination, if id == 91 { 18 } else { 92 });
            replace_active(inventory, slot, item, (item & !1023) | 90);
            out.handled = true;
            out.changed = true;
        } else if id == 93 {
            // Original magma bucket consumes the use even when Place returns false.
            out.handled = true;
        }
    }
    out
}
