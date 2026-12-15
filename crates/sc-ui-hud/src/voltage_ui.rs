use crate::edit_ui::{SliderLayout, rect};
use fluent_bundle::FluentArgs;
use sc_i18n::i18n::I18n;
use sc_world::electric_parameter::Kind;

pub fn width(kind: Kind) -> f32 {
    if kind == Kind::Delay { 540. } else { 320. }
}

pub(crate) fn layout(kind: Kind, level: u8) -> SliderLayout {
    let (x, y, height, value) = match kind {
        Kind::Delay => (30., 198.64401, 43.17801, rect(200., 100.466, 200., 50.)),
        Kind::Voltage => (
            40.,
            109.85867,
            57.570663,
            rect(360., 127.90001, 100., 21.488),
        ),
    };
    SliderLayout {
        x,
        y,
        width: width(kind),
        height,
        fraction: f32::from(level) / f32::from(kind.maximum()),
        value,
    }
}

pub fn value(locale: &I18n, kind: Kind, level: u8) -> String {
    let delay = kind == Kind::Delay;
    let mut args = FluentArgs::new();
    if delay {
        args.set(
            "seconds",
            format!("{:.2}", sc_world::electric_parameter::seconds(level)),
        );
        locale.format("ui-delay-value", Some(&args))
    } else {
        args.set(
            "volts",
            format!("{:.1}", sc_electric::voltage_editor::volts(level)),
        );
        args.set(
            "state",
            locale.text(if level >= 8 {
                "ui-voltage-high"
            } else {
                "ui-voltage-low"
            }),
        );
        locale.format("ui-voltage-value", Some(&args))
    }
}
