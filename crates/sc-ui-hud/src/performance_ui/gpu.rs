//! Whole-frame GPU duration. Completion can arrive on another thread.
use bevy::{
    diagnostic::{Diagnostic, DiagnosticPath, Diagnostics, RegisterDiagnostic},
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp,
        renderer::{RenderGraph, RenderGraphSystems},
    },
};
use sc_client::options::Options;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[cfg(not(target_os = "macos"))]
mod timestamps;

pub(super) const GPU_FRAME: DiagnosticPath = DiagnosticPath::const_new("render/frame_ms");

#[derive(Resource, Clone, Default)]
struct Sample(Arc<AtomicU64>);

pub fn install(app: &mut App) {
    let sample = Sample::default();
    app.insert_resource(sample.clone())
        .register_diagnostic(Diagnostic::new(GPU_FRAME).with_suffix("ms"))
        .add_systems(PreUpdate, publish);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .insert_resource(sample)
            .init_resource::<Enabled>()
            .add_systems(ExtractSchedule, extract);
        #[cfg(not(target_os = "macos"))]
        timestamps::install(render);
        #[cfg(target_os = "macos")]
        render.add_systems(
            RenderGraph,
            measure
                .after(RenderGraphSystems::Render)
                .before(RenderGraphSystems::Submit),
        );
    }
}

#[derive(Resource, Default)]
struct Enabled(bool);

fn extract(options: Extract<Res<Options>>, mut enabled: ResMut<Enabled>) {
    enabled.0 = options.performance;
}

// Metal can return identical timestamps for empty passes. Instead, measure the
// actual command buffers on the GPU timeline without waiting for completion.
#[cfg(target_os = "macos")]
fn measure(
    enabled: Res<Enabled>,
    sample: Res<Sample>,
    queue: Res<bevy::render::renderer::RenderQueue>,
    buffers: Res<bevy::render::renderer::PendingCommandBuffers>,
) {
    if enabled.0 && !buffers.is_empty()
        // Only access the Metal queue while the HAL guard is held.
        && let Some(metal) = unsafe { queue.as_hal::<wgpu::hal::api::Metal>() }
    {
        metal.time_next_submission(sample.0.clone());
    }
}

fn publish(sample: Res<Sample>, mut diagnostics: Diagnostics) {
    let ns = sample.0.swap(0, Ordering::Relaxed);
    if ns > 0 {
        diagnostics.add_measurement(&GPU_FRAME, || ns as f64 / 1e6);
    }
}
