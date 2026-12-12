//! Shared client bridge types, events, and pure notice formatters that keep
//! `sc-client`, `sc-render`, `sc-ui-hud`, and `sc-ui-menu` strictly acyclic.
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use fluent_bundle::FluentArgs;
use sc_i18n::i18n::I18n;

pub const BODY_WIDTH: f32 = 160.;
pub const BODY_HEIGHT: f32 = 4. * 72.;

pub fn poke_amount(phase: f32) -> f32 {
    if phase > 0. {
        (phase.sqrt() * std::f32::consts::PI).sin()
    } else {
        0.
    }
}

#[derive(Resource, Default)]
pub struct DirtyLandscape {
    pub reset: bool,
}

#[derive(Resource, Default)]
pub struct PendingReenter(pub Option<(crate::client::Client, crate::client::Welcome, bool)>);

#[derive(Resource, Clone, Copy)]
pub struct WorldSessionHooks {
    pub enter: fn(&mut World, crate::client::Client, crate::client::Welcome),
    pub clear: fn(&mut World),
    pub reenter: fn(&mut World, crate::client::Client, crate::client::Welcome, bool),
}

#[derive(Resource, Default)]
pub struct PresentationStage {
    pub world_ready: bool,
    pub inventory_ready: bool,
}

pub fn world_active(
    game: Res<crate::Session>,
    stage: Option<Res<PresentationStage>>,
    player: Query<(), With<crate::Player>>,
) -> bool {
    stage.is_none_or(|stage| game.started && stage.world_ready && !player.is_empty())
}

#[derive(Component)]
pub struct Crosshair;

#[derive(Component)]
pub struct TextOutline;

impl TextOutline {
    pub const OFFSETS: [Vec2; 8] = [
        Vec2::new(-1.25, 0.),
        Vec2::new(1.25, 0.),
        Vec2::new(0., -1.25),
        Vec2::new(0., 1.25),
        Vec2::new(-0.88, -0.88),
        Vec2::new(-0.88, 0.88),
        Vec2::new(0.88, -0.88),
        Vec2::new(0.88, 0.88),
    ];

    pub fn with_shadow() -> (Self, TextShadow) {
        (
            Self,
            TextShadow {
                offset: Vec2::splat(2.),
                color: Color::BLACK,
            },
        )
    }
}

pub fn ui_label(value: impl Into<String>, size: f32) -> (Text, TextFont, TextColor) {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::WHITE),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiquidFogKind {
    Water,
    Magma,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LiquidFogData {
    pub kind: LiquidFogKind,
    pub color: [u8; 4],
    pub start: f32,
    pub density: f32,
    pub fog_density: f32,
    pub bottom: f32,
    pub top: f32,
    pub vertical: f32,
    pub sky_visible: bool,
}

impl LiquidFogData {
    pub fn haze(&self, distance: f32) -> f32 {
        (self.density * (distance - self.start)).clamp(0., 1.)
    }
}

#[derive(Resource, Default)]
pub struct LiquidFogPresentation {
    pub active: Option<LiquidFogData>,
    pub applied_falloff: [f32; 2],
    pub applied_color: [f32; 4],
}

#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct PortraitPreview {
    pub skin_open: bool,
}

pub fn ambient_gain(game: &crate::Session) -> f32 {
    let fade = game
        .sleep
        .as_ref()
        .map_or(0., |sleep| sleep.factor)
        .clamp(0., 1.);
    sc_audio::sound_settings::gain(game.sound && game.world_view_visible()) * (1. - 0.85 * fade)
}

pub fn sleep_mix(
    game: Res<crate::Session>,
    assets: Res<AssetServer>,
    mut sounds: Query<(
        &AudioPlayer,
        &mut PlaybackSettings,
        Option<&mut bevy::audio::AudioSink>,
    )>,
) {
    use bevy::audio::AudioSinkPlayback;
    let asleep = game
        .sleep
        .as_ref()
        .is_some_and(|sleep| sleep.sleeping && sleep.factor >= 1.);
    for (player, mut settings, sink) in &mut sounds {
        if !asleep && !settings.muted {
            continue;
        }
        let Some(path) = assets.get_path(player.0.id()) else {
            continue;
        };
        let Ok(cue) = path.path().strip_prefix("imported/Audio") else {
            continue;
        };
        if cue.starts_with("UI")
            || cue == std::path::Path::new("Fire.wav")
            || cue == std::path::Path::new("Rain.wav")
        {
            continue;
        }
        if settings.muted != asleep {
            settings.muted = asleep;
        }
        if let Some(mut sink) = sink {
            if asleep && !sink.is_muted() {
                sink.mute();
            } else if !asleep && sink.is_muted() {
                sink.unmute();
            }
        }
    }
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InputSet;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CursorSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldMenuRequest {
    Open,
    Refresh,
    QuitToHome,
}

#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldMenuActionEvent(pub WorldMenuRequest);

#[derive(Resource, Default)]
pub struct PendingWorldMenuRequest(pub Option<WorldMenuRequest>);

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Message {
    pub text: String,
    pub blinking: bool,
    pub start: f64,
    pub duration: f32,
    pub shade: u8,
}

#[derive(Resource, Default)]
pub struct MessageQueue {
    pub messages: Vec<Message>,
}

impl MessageQueue {
    pub fn display(&mut self, time: f64, text: String, blinking: bool) {
        if text.is_empty() {
            return;
        }
        let duration = if blinking {
            6.
        } else {
            4. + (text.chars().filter(|c| *c == '\n').count() as f32).min(4.)
        };
        self.messages.push(Message {
            text,
            blinking,
            start: time,
            duration,
            shade: 255,
        });
        self.prune(time);
    }

    pub fn prune(&mut self, time: f64) {
        for i in (0..self.messages.len()).rev() {
            let m = &self.messages[i];
            let newer = self.messages.len() - i - 1;
            if time >= m.start + f64::from(m.duration) || newer >= 3 || (newer > 0 && !m.blinking) {
                self.messages.remove(i);
            }
        }
    }

    pub fn update(&mut self, time: f64) {
        for m in &mut self.messages {
            let remain = (m.start + f64::from(m.duration) - time) as f32;
            let elapsed = (time - m.start) as f32;
            let mut factor = if m.blinking {
                remain.clamp(0., 1.)
            } else {
                (3. * elapsed).min(remain).clamp(0., 1.)
            };
            if m.blinking && time - m.start < 0.417 {
                let angle = std::f32::consts::PI * 12. * elapsed;
                let cosine = f64::from(angle).cos() as f32;
                factor *= 0.25 + (1. - 0.25) * (0.5 * (1. - cosine));
            }
            m.shade = (255. * factor).clamp(0., 255.) as u8;
        }
        self.prune(time);
    }
}

#[derive(SystemParam)]
pub struct IncomingMessages<'w> {
    pub time: Res<'w, Time<Real>>,
    pub queue: ResMut<'w, MessageQueue>,
}

pub fn voltage_rejection(reason: &str, locale: &I18n) -> Option<String> {
    Some(locale.text(match reason {
        "voltage:changed" | "delay:changed" => "ui-voltage-changed",
        "voltage:reach" | "delay:reach" => "ui-voltage-reach",
        "voltage:invalid" => "ui-voltage-invalid",
        "delay:invalid" => "ui-delay-invalid",
        _ => return None,
    }))
}

pub fn sleep_notice(reason: sc_world::sleep::Notice, locale: &I18n) -> String {
    use sc_world::sleep::Notice;
    locale.text(match reason {
        Notice::DryLand => "ui-sleep-dry-land",
        Notice::Uncomfortable => "ui-sleep-uncomfortable",
        Notice::NotTired => "ui-sleep-not-tired",
        Notice::TooWet => "ui-sleep-too-wet",
        Notice::Shelter => "ui-sleep-shelter",
        Notice::Faint => "ui-sleep-faint",
        Notice::Falling => "ui-sleep-falling",
        Notice::VeryTired => "ui-sleep-very-tired",
        Notice::Tired => "ui-sleep-tired",
        Notice::Exhausted => "ui-sleep-exhausted",
        Notice::WetWake => "ui-sleep-wet-wake",
        Notice::EarlyWake => "ui-sleep-early-wake",
    })
}

pub fn time_notice(period: sc_world::calendar::Period, locale: &I18n) -> String {
    locale.text(match period {
        sc_world::calendar::Period::Dawn => "ui-time-dawn",
        sc_world::calendar::Period::Noon => "ui-time-noon",
        sc_world::calendar::Period::Dusk => "ui-time-dusk",
        sc_world::calendar::Period::Midnight => "ui-time-midnight",
    })
}

pub fn weapon_notice(reason: sc_world::weapon_aim::Notice, locale: &I18n) -> String {
    use sc_world::weapon_aim::Notice;
    let key = match reason {
        Notice::LoadArrow => "ui-shot-load-arrow",
        Notice::DrawCrossbow => "ui-shot-draw-crossbow",
        Notice::LoadBolt => "ui-shot-load-bolt",
        Notice::LoadPowder => "ui-shot-load-powder",
        Notice::BlindShot => "ui-shot-blind",
        Notice::PvpDisabled => "ui-shot-pvp-disabled",
        Notice::RequiresLevel { item, level } => {
            let mut args = FluentArgs::new();
            args.set("level", level);
            args.set("item", locale.item_name(item, ""));
            return locale.format("ui-shot-requires-level", Some(&args));
        }
    };
    locale.text(key)
}

pub fn food_notice(reason: sc_world::sickness::Notice, locale: &I18n) -> (String, bool, bool) {
    use sc_world::{food::Notice as Food, sickness::Notice};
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
