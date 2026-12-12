//! Presentation-only telemetry. GPU time is never inferred from FPS or CPU time.
use sc_i18n::bitmap_ui::{Face, measure, quads};
use bevy::platform::time::Instant;
use bevy::{
    asset::RenderAssetUsages,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    image::ImageSampler,
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        renderer::RenderDevice,
    },
};
use std::fmt::Write;
mod memory;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web;

const CORNER_PADDING: &str = "     ";

#[derive(Resource, Default)]
pub struct Timing {
    start: Option<Instant>,
    pub cpu_ms: Option<f64>,
    pub next: f64,
    memory: memory::Usage,
    traffic: Option<(f64, sc_electric::wire::Traffic)>,
}
#[derive(Component)]
pub struct Display {
    pub value: String,
    pub scale: f32,
}

#[derive(Resource)]
pub struct DebugFont {
    font: sc_world::hit_values::Font,
    atlas: Handle<Image>,
}
pub fn begin(mut timing: ResMut<Timing>) {
    timing.start = Some(Instant::now());
}
pub fn end(mut timing: ResMut<Timing>) {
    if let Some(start) = timing.start.take() {
        let ms = start.elapsed().as_secs_f64() * 1000.;
        timing.cpu_ms = Some(timing.cpu_ms.map_or(ms, |old| old + 0.1 * (ms - old)));
    }
}

pub fn sample_gpu_for_overlay(
    options: Res<sc_client::options::Options>,
    mut settings: ResMut<bevy::render::diagnostic::RenderDiagnosticsSettings>,
) {
    settings.set_if_neq(bevy::render::diagnostic::RenderDiagnosticsSettings {
        enabled: options.performance,
        min_interval: std::time::Duration::from_millis(100),
    });
}

pub fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) -> bevy::ecs::error::Result {
    let [face]: [Face; 1] = serde_json::from_str(include_str!("../../../data/debug-font24.json"))
        .map_err(|error| format!("Invalid telemetry font: {error}"))?;
    let font = face.font;
    let mut rgba = Vec::with_capacity((font.texture_width * font.texture_height * 4) as usize);
    for [count, alpha] in face.alpha_rle {
        for _ in 0..count {
            rgba.extend_from_slice(&[255, 255, 255, alpha as u8]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: font.texture_width,
            height: font.texture_height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    commands.insert_resource(DebugFont {
        font,
        atlas: images.add(image),
    });
    commands.spawn((
        Display {
            value: String::new(),
            scale: 1.,
        },
        crate::ui::frontend::shadow(),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(3.),
            top: Val::Px(1.),
            display: bevy::ui::Display::None,
            ..default()
        },
        GlobalZIndex(1000),
        Pickable::IGNORE,
    ));
    Ok(())
}
pub fn draw(
    mut commands: Commands,
    debug: Res<DebugFont>,
    mut display: Query<(Entity, &Display, &TextShadow, &mut Node), Changed<Display>>,
) {
    let font = &debug.font;
    let extent = Vec2::new(font.texture_width as f32, font.texture_height as f32);
    for (entity, text, shadow, mut node) in &mut display {
        let size = measure(font, &text.value, text.scale, Vec2::ZERO);
        node.width = Val::Px(size.x);
        node.height = Val::Px(size.y);
        let glyphs = quads(font, &text.value, Vec2::ZERO, text.scale, Vec2::ZERO, 0);
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|parent| {
                for (offset, color) in [
                    (shadow.offset * text.scale, shadow.color),
                    (Vec2::ZERO, Color::WHITE),
                ] {
                    for glyph in &glyphs {
                        // The original glyphs align with whole texels in the atlas.
                        let rect = Rect::from_corners(
                            (glyph.uv.min * extent).round(),
                            (glyph.uv.max * extent).round(),
                        );
                        parent.spawn((
                            Pickable::IGNORE,
                            ImageNode {
                                image: debug.atlas.clone(),
                                rect: Some(rect),
                                color,
                                ..default()
                            },
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(glyph.position.x + offset.x),
                                top: Val::Px(glyph.position.y + offset.y),
                                width: Val::Px(glyph.size.x),
                                height: Val::Px(glyph.size.y),
                                ..default()
                            },
                        ));
                    }
                }
            });
    }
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

fn usage_label(ms: Option<f64>, frame_ms: Option<f64>) -> String {
    let Some(ms) = ms else {
        return "-% - ms".into();
    };
    let Some(frame_ms) = frame_ms.filter(|time| time.is_finite() && *time > 0.) else {
        return format!("-% {ms:.1} ms");
    };
    let percent = (100. * ms / frame_ms).clamp(0., 100.);
    format!("{percent:.0}% {ms:.1} ms")
}

fn bandwidth_sample(
    previous: &mut Option<(f64, sc_electric::wire::Traffic)>,
    now: f64,
    current: Option<sc_electric::wire::Traffic>,
) -> Option<(f64, f64)> {
    let Some(current) = current else {
        *previous = None;
        return None;
    };
    let (last_t, prev) = previous.replace((now, current))?;
    let dt = now - last_t;
    (prev.id == current.id && dt > 0. && current.received >= prev.received && current.sent >= prev.sent)
        .then(|| {
            (
                (current.received - prev.received) as f64 / dt,
                (current.sent - prev.sent) as f64 / dt,
            )
        })
}

fn bandwidth_label(down_bps: f64, up_bps: f64) -> String {
    let peak = down_bps.max(up_bps);
    if peak >= 1024. * 1024. {
        format!("D{:.2} U{:.2} MB/s", down_bps / (1024. * 1024.), up_bps / (1024. * 1024.))
    } else if peak >= 1024. {
        format!("D{:.1} U{:.1} KB/s", down_bps / 1024., up_bps / 1024.)
    } else {
        format!("D{down_bps:.0} U{up_bps:.0} B/s")
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "independent client telemetry, UI layout and physical display resources"
)]
pub fn update(
    mut nodes: Query<(&mut Display, &mut Node)>,
    options: Res<sc_client::options::Options>,
    diagnostics: Res<DiagnosticsStore>,
    time: Res<Time<Real>>,
    mut timing: ResMut<Timing>,
    client: Res<sc_client::client::Client>,
    scale: Res<UiScale>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    render_device: Option<Res<RenderDevice>>,
) {
    let visible = options.performance;
    let now = time.elapsed_secs_f64();
    // Performance overlay rounds the physical root scale to 1..4.
    // Compensate for both Bevy UI scaling and OS DPI so each source pixel
    // occupies an integer number of screen pixels, including after resizing.
    let physical = scale.0 * window.scale_factor();
    let pixel_scale = physical.clamp(1., 4.).round_ties_even() / physical;
    let refreshed = if !visible {
        timing.traffic = None;
        timing.next = 0.;
        None
    } else if now >= timing.next {
        timing.next = now + 1.;
        timing.memory.sample(now, render_device.as_deref());
        let fps = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(bevy::diagnostic::Diagnostic::smoothed);
        let frame_ms = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
            .and_then(bevy::diagnostic::Diagnostic::smoothed);
        let gpu = gpu_time(&diagnostics);
        let whole = |n: Option<f64>| n.map_or_else(|| "-".to_owned(), |v| format!("{v:.0}"));
        let mut value = format!(
            "CPUMEM {}, GPUMEM {}, CPU {}, GPU {}",
            memory::label(timing.memory.cpu),
            memory::label(timing.memory.gpu),
            usage_label(timing.cpu_ms, frame_ms),
            usage_label(gpu, frame_ms),
        );
        let bandwidth = bandwidth_sample(
            &mut timing.traffic,
            now,
            client.connected.then(|| client.traffic()).flatten(),
        );
        if client.connected {
            let _ = write!(
                value,
                ", NET {} ms",
                whole(client.rtt.milliseconds(client.rtt.now()))
            );
            if let Some((down, up)) = bandwidth {
                let _ = write!(value, " {}", bandwidth_label(down, up));
            }
        }
        let _ = write!(value, ", FPS {}{CORNER_PADDING}", whole(fps));
        Some(value)
    } else {
        None
    };
    for (mut text, mut node) in &mut nodes {
        if text.scale != pixel_scale {
            text.scale = pixel_scale;
        }
        node.reborrow()
            .map_unchanged(|node| &mut node.display)
            .set_if_neq(if visible {
                bevy::ui::Display::Flex
            } else {
                bevy::ui::Display::None
            });
        if let Some(value) = &refreshed {
            text.value.clone_from(value);
        }
    }
}

#[test]
fn usage_labels_use_the_frame_duration_and_preserve_missing_measurements() {
    assert_eq!(usage_label(Some(1.), Some(3.)), "33% 1.0 ms");
    assert_eq!(usage_label(Some(5.), Some(4.)), "100% 5.0 ms");
    assert_eq!(usage_label(Some(1.), Some(0.)), "-% 1.0 ms");
    assert_eq!(usage_label(None, Some(3.)), "-% - ms");
}

#[test]
fn bandwidth_samples_compute_rates_and_reset_on_reconnect() {
    let sample = |id, received, sent| sc_electric::wire::Traffic { id, received, sent };
    let mut prev = None;
    assert_eq!(bandwidth_sample(&mut prev, 1., Some(sample(1, 1000, 200))), None);
    assert_eq!(
        bandwidth_sample(&mut prev, 2., Some(sample(1, 22528, 3476))),
        Some((21528., 3276.))
    );
    // Reconnect resets even if the new connection's counters already exceed the old ones.
    assert_eq!(
        bandwidth_sample(&mut prev, 3., Some(sample(2, 50000, 9000))),
        None
    );
    assert_eq!(
        bandwidth_sample(&mut prev, 4., Some(sample(2, 50512, 9128))),
        Some((512., 128.))
    );
    assert_eq!(bandwidth_sample(&mut prev, 5., None), None);
    assert_eq!(prev, None);
    assert_eq!(bandwidth_label(512., 128.), "D512 U128 B/s");
    assert_eq!(bandwidth_label(21.3 * 1024., 3.2 * 1024.), "D21.3 U3.2 KB/s");
    assert_eq!(
        bandwidth_label(1.5 * 1024. * 1024., 64. * 1024.),
        "D1.50 U0.06 MB/s"
    );
}

#[test]
fn fps_suffix_reserves_five_space_advances() {
    let [face]: [Face; 1] = serde_json::from_str(include_str!("../../../data/debug-font24.json")).unwrap();
    let width = |text: &str| measure(&face.font, text, 1., Vec2::ZERO).x;
    assert!(width(" ") > 0.);
    assert_eq!(
        width(&format!("FPS 120{CORNER_PADDING}")),
        width("FPS 120") + 5. * width(" "),
    );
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
