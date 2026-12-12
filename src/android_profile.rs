use sc_client::{
    Player,
    Session,
};
use sc_ui_hud::performance_ui;
use bevy::{
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::{diagnostic::RenderDiagnosticsPlugin, view::Msaa},
    window::PresentMode,
};
use std::{
    error::Error,
    num::NonZeroU32,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

static SQUARE_TERRAIN: AtomicBool = AtomicBool::new(false);
static PBR_TERRAIN_SHADER: AtomicBool = AtomicBool::new(false);
static UNCACHED_CORNER_LIGHT: AtomicBool = AtomicBool::new(false);

pub(crate) fn radial_terrain() -> bool {
    !SQUARE_TERRAIN.load(Ordering::Relaxed)
}
pub(crate) fn unlit_terrain_shader() -> bool {
    !PBR_TERRAIN_SHADER.load(Ordering::Relaxed)
}
pub(crate) fn cache_corner_light() -> bool {
    !UNCACHED_CORNER_LIGHT.load(Ordering::Relaxed)
}

pub(crate) struct Settings {
    pub save: PathBuf,
    pub latency: NonZeroU32,
    pub present: PresentMode,
    diagnostics: bool,
    sampled_diagnostics: bool,
    msaa: Msaa,
    scene_scale: Option<u32>,
}

impl Settings {
    pub(crate) fn load() -> Result<Self, Box<dyn Error>> {
        let files = bevy::android::ANDROID_APP
            .get()
            .and_then(|app| app.internal_data_path())
            .ok_or("Cannot locate Android benchmark storage")?;
        let path = files.join("fps-bench.txt");
        let config = std::fs::read_to_string(&path).map_err(|error| {
            format!(
                "Cannot read {} ({error}). Start the APK with tools/profile_android.py",
                path.display()
            )
        })?;
        let mut fields = config.split_whitespace();
        let world = fields.next().ok_or("Missing benchmark world")?;
        if !world
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err("Invalid benchmark world directory".into());
        }
        let latency = fields
            .next()
            .ok_or("Missing benchmark frame queue depth")?
            .parse()?;
        let present = match fields.next() {
            Some("fifo") => PresentMode::Fifo,
            Some("mailbox") => PresentMode::Mailbox,
            _ => return Err("Unknown benchmark presentation mode".into()),
        };
        let diagnostics = fields.next() == Some("diagnostics");
        bevy_render::android_profile::set_extra_submit(fields.next() != Some("skip"));
        let msaa = match fields.next() {
            Some("1") => Msaa::Off,
            Some("2") => Msaa::Sample2,
            _ => Msaa::Sample4,
        };
        let mut sampled_diagnostics = false;
        let mut scene_scale = Some(100);
        for flag in fields {
            match flag {
                "sampled-diagnostics" => sampled_diagnostics = true,
                "square-terrain" => SQUARE_TERRAIN.store(true, Ordering::Relaxed),
                "pbr-terrain-shader" => PBR_TERRAIN_SHADER.store(true, Ordering::Relaxed),
                "uncached-corner-light" => UNCACHED_CORNER_LIGHT.store(true, Ordering::Relaxed),
                "scene-80" => scene_scale = Some(80),
                "scene-90" => scene_scale = Some(90),
                "scene-auto" => scene_scale = None,
                _ => (),
            }
        }
        Ok(Self {
            save: files.join("Worlds").join(world).join("world.server.json"),
            latency,
            present,
            diagnostics,
            sampled_diagnostics,
            msaa,
            scene_scale,
        })
    }

    pub(crate) fn install(&self, app: &mut App) {
        crate::android_scene_scale::install(app, self.scene_scale);
        let msaa = self.msaa;
        app.add_systems(
            PostStartup,
            move |player: Option<Single<&mut Msaa, With<Player>>>| {
                if let Some(mut player) = player {
                    **player = msaa;
                }
                bevy::log::info!("SCB benchmark android-profile enabled");
                bevy::log::info!("SCB benchmark player MSAA: {msaa:?}");
                bevy::log::info!("SCB benchmark radial terrain: {}", radial_terrain());
                bevy::log::info!(
                    "SCB benchmark unlit terrain shader: {}",
                    unlit_terrain_shader()
                );
                bevy::log::info!("SCB benchmark cache corner light: {}", cache_corner_light());
            },
        )
        .add_systems(Last, log_position);
        if self.diagnostics {
            app.add_plugins(RenderDiagnosticsPlugin)
                .add_systems(Last, log_gpu);
            if self.sampled_diagnostics {
                app.add_systems(Last, performance_ui::sample_gpu_for_overlay);
            }
            bevy::log::info!(
                "SCB benchmark sampled GPU diagnostics: {}",
                self.sampled_diagnostics
            );
        }
    }
}

fn log_position(
    game: Res<Session>,
    time: Res<Time<Real>>,
    mut last: Local<u32>,
    player: Option<Single<&Transform, With<Player>>>,
) {
    let Some(player) = player else {
        return;
    };
    let second = time.elapsed_secs() as u32;
    if game.playing && second != *last {
        *last = second;
        let p = player.translation;
        bevy::log::info!(
            "SCB benchmark position: {second} {:.2} {:.2} {:.2}",
            p.x,
            p.y,
            p.z
        );
    }
}

fn log_gpu(time: Res<Time<Real>>, mut next: Local<f64>, diagnostics: Res<DiagnosticsStore>) {
    let now = time.elapsed_secs_f64();
    if now < *next {
        return;
    }
    *next = now + 1.;
    let mut passes: Vec<_> = diagnostics
        .iter()
        .filter_map(|diagnostic| {
            let measurement = diagnostic.measurement()?;
            let path = diagnostic.path().to_string();
            (measurement.time.elapsed().as_secs_f32() < 0.75 && path.ends_with("/elapsed_gpu"))
                .then_some((path, measurement.value))
        })
        .collect();
    passes.sort_unstable_by(|left, right| right.1.total_cmp(&left.1));
    passes.truncate(16);
    let total = performance_ui::gpu_time(&diagnostics);
    bevy::log::info!("SCB benchmark GPU: total {total:?} ms, passes {passes:?}");
}
