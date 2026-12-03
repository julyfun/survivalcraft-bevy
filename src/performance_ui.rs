//! Presentation-only telemetry. GPU time is never inferred from FPS or CPU time.
use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
};
use std::time::Instant;
#[derive(Resource, Default)]
pub struct Timing {
    start: Option<Instant>,
    pub cpu_ms: Option<f64>,
    pub(crate) next: f64,
}
#[derive(Component)]
pub struct Display;
pub fn begin(mut timing: ResMut<Timing>) {
    timing.start = Some(Instant::now());
}
pub fn end(mut timing: ResMut<Timing>) {
    if let Some(start) = timing.start.take() {
        let ms = start.elapsed().as_secs_f64() * 1000.;
        timing.cpu_ms = Some(timing.cpu_ms.map_or(ms, |old| old + 0.1 * (ms - old)));
    }
}
pub fn setup(mut commands: Commands) {
    commands.spawn((
        Display,
        crate::bitmap_ui::BitmapText::new("", 0),
        crate::native_fonts::NoShadow,
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(86.),
            top: Val::Px(8.),
            display: bevy::ui::Display::None,
            ..default()
        },
        GlobalZIndex(35),
        Pickable::IGNORE,
    ));
}
/// Sum outermost disjoint spans only; ancestors already include nested passes.
pub fn gpu_total(rows: &[(String, f64)]) -> Option<f64> {
    let mut spans: Vec<_> = rows
        .iter()
        .filter_map(|(path, time)| {
            path.strip_suffix("/elapsed_gpu")
                .filter(|_| time.is_finite() && *time >= 0.)
                .map(|name| (name, *time))
        })
        .collect();
    if spans.is_empty() {
        return None;
    }
    // Sort by path components so a parent's entire subtree is contiguous,
    // including when sibling names contain spaces or punctuation. Icon warmup
    // can produce thousands of spans; never compare every pair of spans.
    spans.sort_unstable_by(|(a, _), (b, _)| a.split('/').cmp(b.split('/')));
    let mut root: Option<&str> = None;
    let mut total = 0.;
    for (name, time) in spans {
        if root.is_some_and(|parent| {
            name == parent
                || name
                    .strip_prefix(parent)
                    .is_some_and(|rest| rest.starts_with('/'))
        }) {
            continue;
        }
        root = Some(name);
        total += time;
    }
    Some(total)
}
pub fn gpu_time(diagnostics: &DiagnosticsStore) -> Option<f64> {
    gpu_total(
        &diagnostics
            .iter()
            .filter(|d| {
                d.measurement()
                    .is_some_and(|m| m.time.elapsed().as_secs_f32() < 0.75)
            })
            .filter_map(|d| d.smoothed().map(|v| (d.path().to_string(), v)))
            .collect::<Vec<_>>(),
    )
}
#[expect(
    clippy::too_many_arguments,
    reason = "independent client telemetry, UI layout and physical display resources"
)]
pub fn update(
    mut nodes: Query<(&mut crate::bitmap_ui::BitmapText, &mut Node), With<Display>>,
    options: Res<crate::client_options::Options>,
    game: Res<crate::Session>,
    diagnostics: Res<DiagnosticsStore>,
    time: Res<Time<Real>>,
    mut timing: ResMut<Timing>,
    client: Res<crate::client::Client>,
    scale: Res<UiScale>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
) {
    let visible = options.performance && game.started;
    // PerformanceManager.Draw rounds the physical root scale to 1..4.
    // Compensate for both Bevy UI scaling and OS DPI so each source pixel
    // occupies an integer number of screen pixels, including after resizing.
    let physical = scale.0 * window.scale_factor();
    let pixel_scale = physical.clamp(1., 4.).round_ties_even() / physical;
    for (mut text, mut node) in &mut nodes {
        if text.scale != pixel_scale {
            text.scale = pixel_scale;
        }
        node.display = if visible {
            bevy::ui::Display::Flex
        } else {
            bevy::ui::Display::None
        };
        if !visible || time.elapsed_secs_f64() < timing.next {
            continue;
        }
        timing.next = time.elapsed_secs_f64() + 0.25;
        let fps = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(bevy::diagnostic::Diagnostic::smoothed);
        let gpu = gpu_time(&diagnostics);
        let number = |n: Option<f64>, digits: usize| {
            n.map_or_else(|| "-".to_owned(), |v| format!("{v:.digits$}"))
        };
        text.value = format!(
            "FPS {}   CPU {} ms   GPU {} ms   NET {} ms",
            number(fps, 0),
            number(timing.cpu_ms, 1),
            number(gpu, 1),
            number(client.rtt.milliseconds(client.rtt.now()), 0)
        );
    }
}
#[cfg(test)]
#[test]
fn gpu_time_excludes_nested_passes_and_never_invents_missing_measurements() {
    assert_eq!(gpu_total(&[]), None);
    assert_eq!(
        gpu_total(&[
            ("render/main/elapsed_gpu".into(), 4.),
            ("render/main/opaque/elapsed_gpu".into(), 3.),
            ("render/main alpha/elapsed_gpu".into(), 0.),
            ("render/shadows/elapsed_gpu".into(), 2.),
            ("render/main/elapsed_cpu".into(), 99.)
        ]),
        Some(6.)
    );
}
