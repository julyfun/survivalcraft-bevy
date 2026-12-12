//! Client panel measurements and drawing rules, independent of window APIs.
use sc_world::weapon_editor::{CrossbowAction, can_pull};
pub fn bar_color(value: f32, row: u8) -> [u8; 4] {
    let blend = ((value.clamp(0., 1.) - (2. - f32::from(row)) / 3.) * 3.).clamp(0., 1.);
    std::array::from_fn(|i| {
        ([24., 24., 24., 64.][i] + ([32., 128., 0., 255.][i] - [24., 24., 24., 64.][i]) * blend)
            as u8
    })
}
// Widget-local units are a presentation adapter, never part of a network command.
pub fn draw_position(draw: u8) -> f32 {
    f32::from(draw) * 5.4 + 85.
}
pub fn position_draw(position: f32) -> u8 {
    ((position - 85.) / 5.4).round_ties_even().clamp(0., 15.) as u8
}
#[derive(Default, Debug)]
pub struct Pull {
    pub offset: Option<f32>,
}
impl Pull {
    pub fn begin(&mut self, value: u32, point: [f32; 2], width: f32) -> bool {
        let offset = point[1] - draw_position(((value >> 14) & 15) as u8);
        if can_pull(value) && (point[0] - width / 2.).abs() < 25. && offset.abs() < 25. {
            self.offset = Some(offset);
            true
        } else {
            false
        }
    }
    pub fn press(&self, y: f32) -> Option<CrossbowAction> {
        self.offset
            .map(|offset| CrossbowAction::Pull(position_draw(y - offset)))
    }
    pub fn release(&mut self) -> Option<CrossbowAction> {
        self.offset.take().map(|_| CrossbowAction::Release)
    }
}
