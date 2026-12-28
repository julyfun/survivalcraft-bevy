use crate::edit_ui::{SliderLayout, rect};
use bevy::prelude::*;
use fluent_bundle::FluentArgs;
use sc_electric::piston::{PistonMode, PistonSettings};
use sc_i18n::i18n::I18n;

pub const WIDTH: f32 = 270.;

pub fn title(mode: PistonMode) -> &'static str {
    match mode {
        PistonMode::Pushing => "ui-piston-title",
        PistonMode::Pulling => "ui-piston-pulling-title",
        PistonMode::StrictPulling => "ui-piston-strict-title",
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Extension,
    Pull,
    Speed,
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Self::Extension => "ui-piston-extension",
            Self::Pull => "ui-piston-pull",
            Self::Speed => "ui-piston-speed",
        }
    }

    pub fn center(self, mode: PistonMode) -> Option<f32> {
        let spacing = if mode == PistonMode::Pushing {
            37.5
        } else {
            75.
        };
        Some(
            199. + match self {
                Self::Extension => -spacing,
                Self::Pull if mode == PistonMode::Pushing => return None,
                Self::Pull => 0.,
                Self::Speed => spacing,
            },
        )
    }

    pub(crate) fn layout(self, mode: PistonMode, settings: PistonSettings) -> Option<SliderLayout> {
        let y = self.center(mode)?;
        Some(SliderLayout {
            x: 195.,
            y: y - 22.5,
            width: WIDTH,
            height: 45.,
            fraction: self.fraction(settings),
            value: rect(465., y - 11., 120., 22.),
        })
    }

    fn range(self) -> (u8, u8) {
        if self == Self::Speed { (0, 3) } else { (1, 8) }
    }

    fn field(self, settings: &mut PistonSettings) -> &mut u8 {
        match self {
            Self::Extension => &mut settings.max_extension,
            Self::Pull => &mut settings.pull_count,
            Self::Speed => &mut settings.speed,
        }
    }

    pub fn drag(self, settings: &mut PistonSettings, fraction: f32) {
        let (min, max) = self.range();
        *self.field(settings) = min + (fraction * f32::from(max - min)).round_ties_even() as u8;
    }

    pub fn fraction(self, mut settings: PistonSettings) -> f32 {
        let (min, max) = self.range();
        f32::from(*self.field(&mut settings) - min) / f32::from(max - min)
    }

    pub fn value(self, locale: &I18n, mut settings: PistonSettings) -> String {
        let level = *self.field(&mut settings);
        if self == Self::Speed {
            locale.text(
                [
                    "ui-piston-fast",
                    "ui-piston-medium",
                    "ui-piston-slow",
                    "ui-piston-very-slow",
                ][level as usize],
            )
        } else {
            let mut args = FluentArgs::new();
            args.set("count", level);
            locale.format("ui-piston-blocks", Some(&args))
        }
    }
}
