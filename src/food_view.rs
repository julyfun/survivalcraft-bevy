//! Client language adapter for stable server physiology reasons.
pub fn notice(reason: crate::sickness::Notice, locale: &crate::i18n::I18n) -> (String, bool, bool) {
    use crate::{food::Notice as Food, sickness::Notice};
    let key = match reason {
        Notice::Food(Food::TooSick) => "ui-food-too-sick",
        Notice::Food(Food::Full) => "ui-food-full",
        Notice::Food(Food::VeryRisky) => "ui-food-very-risky",
        Notice::Food(Food::Risky) => "ui-food-risky",
        Notice::Food(Food::OverSatiated) => "ui-food-over-satiated",
        Notice::Food(Food::Repeated) => "ui-food-repeated",
        Notice::Food(Food::WellFed) => "ui-food-well-fed",
        Notice::Food(Food::Good) => "ui-food-good",
        Notice::Nausea => "ui-food-nausea",
    };
    (locale.text(key), true, reason != Notice::Food(Food::Good))
}
