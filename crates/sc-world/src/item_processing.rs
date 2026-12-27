//! Device-independent inventory processing, selected by the target item's
//! registered behavior before the ordinary drag merge/swap path.
use crate::inventory::Slot;

/// All three original weapon behaviors accept one item at a time. The new value
/// preserves wear, draw/hammer state and unused data bits, and clears light like
/// Terrain.MakeBlockValue. A loaded weapon never accepts a second load.
pub fn replacement(target: Slot, incoming: u32) -> Option<u32> {
    if target.count == 0 {
        return None;
    }
    if let Some(installed) = crate::plugin_items::install_attachment(target, incoming) {
        return Some(installed);
    }
    let mut data = target.value >> 14;
    let contents = target.value & 1023;
    let source = incoming & 1023;
    let kind = (incoming >> 14) & 15;
    match contents {
        191 if source == 192 && matches!(kind, 0..=4 | 8) && data & 0xf0 == 0 => {
            data = (data & !0xf0) | (((kind + 1) & 15) << 4);
        }
        200 if source == 192 && matches!(kind, 5..=7) && data & 0xff == 15 => {
            data = (data & !0xf0) | (((kind + 1) & 15) << 4);
        }
        212 => {
            let state = data & 3;
            if !matches!((state, source), (0, 109) | (1, 205) | (2, 214)) {
                return None;
            }
            let bullet = if state == 2 {
                if kind > 2 {
                    return None;
                }
                (kind + 1) << 3
            } else {
                0
            };
            data = (data & !0x3b) | (state + 1) | bullet;
        }
        _ => return None,
    }
    Some(contents | (data << 14))
}

#[cfg(test)]
#[path = "item_processing_tests.rs"]
mod tests;
