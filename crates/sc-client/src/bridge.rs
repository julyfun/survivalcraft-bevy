//! Shared client bridge types, events, and pure notice formatters that keep
//! `sc-client`, `sc-render`, `sc-ui-hud`, and `sc-ui-menu` strictly acyclic.
use bevy::prelude::*;
use fluent_bundle::FluentArgs;
use sc_i18n::i18n::I18n;

pub const BODY_WIDTH: f32 = 160.;
pub const BODY_HEIGHT: f32 = 4. * 72.;

pub fn run_weight(speed: f32) -> f32 {
    ((speed - 2.25) / 0.85).clamp(0., 1.)
}

/// Hold the weapon across the body, seat each remaining load, then push it forward.
pub struct ReloadPose {
    pub turn: f32,
    pub press: f32,
    pub push: f32,
}

pub fn reload_pose(weapon: u32, t: f32) -> ReloadPose {
    use sc_world::weapon_editor::{Instruction, instruction};
    let stages = match instruction(weapon) {
        Instruction::LoadPowder => 3.,
        Instruction::LoadWad => 2.,
        _ => 1.,
    };
    let ease = |v: f32| {
        let x = v.clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    // Complete the last press before rotating back to the sights.
    let turn = ease(t / 0.16) * ease((1. - t) / 0.13);
    let cycle = (t * stages).fract();
    ReloadPose {
        turn,
        press: turn * ease((cycle - 0.29) / 0.28) * ease((0.9 - cycle) / 0.25),
        push: ease((t - 0.76) / 0.14) * ease((1. - t) / 0.1),
    }
}

#[test]
fn musket_seats_only_the_remaining_loads() {
    for (loaded, count) in [(0, 3), (1, 2), (2, 1)] {
        let pose = |tick: i32| reload_pose(212 | (loaded << 14), tick as f32 / (10 * count) as f32);
        for i in 0..count {
            assert_eq!(pose(i * 10).press, 0.);
            assert_eq!(pose(i * 10 + 6).press, 1.);
        }
        for tick in [0, 10 * count] {
            let p = pose(tick);
            assert_eq!([p.turn, p.press, p.push], [0.; 3]);
        }
    }
}

pub fn poke_amount(phase: f32) -> f32 {
    if phase > 0. && phase < 1. {
        (phase.sqrt() * std::f32::consts::PI).sin()
    } else {
        0.
    }
}

/// Bounded one-tick presentation interpolator for 30 Hz authoritative poke phase.
#[derive(Clone, Copy, Debug, Default)]
pub struct PokePhase {
    from: f32,
    target: f32,
    elapsed: f32,
    authority: f32,
}

impl PokePhase {
    pub fn new(authority: f32) -> Self {
        Self {
            from: authority,
            target: authority,
            elapsed: sc_world::protocol::DT,
            authority,
        }
    }

    pub fn value(&self) -> f32 {
        let alpha = (self.elapsed / sc_world::protocol::DT).clamp(0., 1.);
        let raw = self.from + (self.target - self.from) * alpha;
        if raw >= 1. {
            if self.authority == 0. {
                0.
            } else {
                raw - raw.floor()
            }
        } else {
            raw.max(0.)
        }
    }

    pub fn advance(&mut self, authority: f32, dt: f32) -> f32 {
        const MAX_STEP: f32 = 0.35;
        let dt = dt.max(0.);
        if dt > 0. && authority != self.authority {
            let current = self.value();
            let previous = self.authority;
            self.authority = authority;
            self.elapsed = 0.;
            if authority == 0. {
                if current > 0. && 1. - previous <= MAX_STEP {
                    self.from = current;
                    self.target = 1.;
                } else {
                    self.from = 0.;
                    self.target = 0.;
                }
            } else if authority < previous && 1. - previous + authority > MAX_STEP {
                self.from = authority;
                self.target = authority;
            } else {
                self.from = current;
                self.target = if current > authority {
                    1. + authority
                } else {
                    authority
                };
            }
        }
        self.elapsed = (self.elapsed + dt).min(sc_world::protocol::DT);
        self.value()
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
    pub enter: fn(&mut World, crate::client::Client, crate::client::Welcome) -> Result<(), String>,
    pub clear: fn(&mut World),
    pub reenter: fn(&mut World, crate::client::Client, crate::client::Welcome, bool),
}

#[derive(Component)]
pub struct WorldScoped;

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
        Vec2::new(-0.9, 0.),
        Vec2::new(0.9, 0.),
        Vec2::new(0., -0.9),
        Vec2::new(0., 0.9),
        Vec2::new(-0.64, -0.64),
        Vec2::new(-0.64, 0.64),
        Vec2::new(0.64, -0.64),
        Vec2::new(0.64, 0.64),
    ];

    pub fn with_shadow() -> (Self, TextShadow) {
        (
            Self,
            TextShadow {
                offset: Vec2::ONE,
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

#[derive(Resource, Default)]
pub struct ChatInputState {
    pub open: bool,
    pub closed_this_frame: bool,
    pub opened_this_frame: bool,
}

impl ChatInputState {
    pub fn blocks(&self) -> bool {
        self.open || self.closed_this_frame || self.opened_this_frame
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformTextResult {
    Commit,
    Cancel,
}

#[derive(Resource, Clone, Copy)]
pub struct PlatformTextHooks {
    pub open: fn(label: &str, value: &str, password: bool, ok: &str, cancel: &str) -> bool,
    pub take: fn() -> Option<(PlatformTextResult, String)>,
    pub dismiss: fn(),
}

pub fn edit_rejection(reason: &str, locale: &I18n) -> Option<String> {
    Some(locale.text(match reason {
        "voltage:changed" | "delay:changed" | "piston:changed" | "program:changed"
        | "dispenser:changed" | "sign:changed" => "ui-voltage-changed",
        "voltage:reach" | "delay:reach" | "piston:reach" | "program:reach"
        | "dispenser:reach" | "sign:reach" => "ui-voltage-reach",
        "voltage:invalid" => "ui-voltage-invalid",
        "piston:invalid" => "ui-piston-invalid",
        "delay:invalid" => "ui-delay-invalid",
        "chat:rate_limit" => "ui-chat-rate-limit",
        "chat:too_long" => "ui-chat-too-long",
        "chat:empty" => "ui-chat-empty",
        "chat:player_not_found" => "ui-chat-player-not-found",
        "chat:ambiguous_target" => "ui-chat-ambiguous-target",
        "chat:self_whisper" => "ui-chat-self-whisper",
        "chat:invalid_target" => "ui-chat-invalid-target",
        "chat:whisper_syntax" => "ui-chat-whisper-syntax",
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

#[cfg(test)]
mod poke_phase_tests {
    use super::*;

    #[test]
    fn thirty_hz_poke_interpolates_smoothly_at_120_hz_including_wrap_and_finish() {
        let mut phase = PokePhase::default();
        let dt = sc_world::protocol::DT / 4.;
        let mut previous = 0.;
        // Smooth forward steps across 30 Hz ticks (speed = 4/s => 4/30 per tick).
        for step in 1..=6 {
            let auth = step as f32 * (4. * sc_world::protocol::DT);
            for _ in 0..4 {
                let sample = phase.advance(auth, dt);
                assert!(sample > previous && sample <= auth + 1e-5);
                previous = sample;
            }
        }
        // Continuous digging wrap-around: 0.80 -> 0.9333 -> 0.0667.
        let mut wrapped = false;
        let mut last = previous;
        for auth in [0.9333_f32, 0.0667_f32] {
            for _ in 0..4 {
                let sample = phase.advance(auth, dt);
                if sample < last {
                    wrapped = true;
                }
                last = sample;
            }
        }
        assert!(wrapped);
        assert!((last - 0.0667).abs() < 1e-3);

        // Swing finish: 0.88 -> 0.0 smoothly completes to exact 0.0.
        let mut finishing = PokePhase::new(0.88);
        let mid = finishing.advance(0., sc_world::protocol::DT * 0.5);
        assert!(mid > 0.9 && mid < 1.);
        assert_eq!(finishing.advance(0., sc_world::protocol::DT * 0.5), 0.);
        assert_eq!(poke_amount(1.), 0.);
    }

    #[test]
    fn poke_phase_handles_irregular_intervals_restart_and_pause() {
        // Early snapshot arrival before previous DT completed must stay forward.
        let mut phase = PokePhase::default();
        let first = phase.advance(0.2, sc_world::protocol::DT * 0.25);
        assert!(first > 0. && first < 0.2);
        let second = phase.advance(0.4, sc_world::protocol::DT * 0.25);
        assert!(second > first && second < 0.4);

        // Pause (dt == 0) freezes output.
        assert_eq!(phase.advance(0.6, 0.), second);

        // Mid-swing and late-swing restarts reset cleanly instead of wrapping.
        for from in [0.35_f32, 0.6_f32] {
            let mut restarting = PokePhase::new(from);
            let restarted = restarting.advance(0.0001, sc_world::protocol::DT * 0.25);
            assert!((restarted - 0.0001).abs() < 1e-5);
        }

        // Early cancellation to 0 resets immediately instead of accelerating through a strike.
        let mut cancelled = PokePhase::new(0.25);
        assert_eq!(cancelled.advance(0., sc_world::protocol::DT * 0.25), 0.);
    }
}

/// Sample a replicated swing on the render clock. Never predict a new attack.
#[derive(Default)]
pub(crate) struct SwingClock {
    received: f32,
    elapsed: f32,
}

impl SwingClock {
    pub fn sample(
        &mut self,
        view: Option<sc_world::slash::View>,
        dt: f32,
    ) -> Option<sc_world::slash::View> {
        let Some(mut view) = view else {
            *self = Self::default();
            return None;
        };
        if view.elapsed < self.received || self.elapsed == 0. && view.elapsed > 0. {
            self.elapsed = view.elapsed;
        } else {
            self.elapsed =
                (self.elapsed + dt).clamp(view.elapsed, view.elapsed + 2. * sc_world::protocol::DT);
        }
        self.received = view.elapsed;
        view.elapsed = self.elapsed.min(view.clip.duration);
        Some(view)
    }
}

#[test]
fn swing_clock_moves_between_packets_and_stops_on_cancel() {
    use sc_world::slash::{Moves, View};
    let mut clock = SwingClock::default();
    let mut view = View {
        clip: Moves::bundled().machete[0],
        elapsed: 0.15,
        pitch: 0.,
        yaw: 0.,
    };
    let mut now = clock.sample(Some(view), 0.).unwrap().elapsed;
    for _ in 0..6 {
        let next = clock.sample(Some(view), 1. / 120.).unwrap().elapsed;
        assert!(next > now);
        now = next;
    }
    assert_eq!(clock.sample(Some(view), 0.).unwrap().elapsed, now);
    assert!(clock.sample(Some(view), 1.).unwrap().elapsed <= 0.15 + 2. / 30.);
    view.elapsed = 0.03;
    assert_eq!(clock.sample(Some(view), 0.01).unwrap().elapsed, 0.03);
    assert!(clock.sample(None, 0.).is_none());
}
