//! Use pass boundaries for timestamps on both native and WebGPU. Bracket render
//! command buffers with empty compute passes, and map one sample at a time.
use bevy::{
    diagnostic::{Diagnostic, DiagnosticPath, Diagnostics, RegisterDiagnostic},
    platform::time::Instant,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        renderer::{
            PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue,
        },
    },
};
use sc_client::options::Options;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use wgpu::{
    Buffer, BufferDescriptor, BufferUsages, CommandEncoder, CommandEncoderDescriptor,
    ComputePassDescriptor, ComputePassTimestampWrites, Features, MapMode, QuerySet,
    QuerySetDescriptor, QueryType,
};

pub(super) const GPU_FRAME: DiagnosticPath = DiagnosticPath::const_new("render/frame_ms");
const SAMPLE_BYTES: u64 = 16;

// Mapping can complete on a different thread from the main world.
#[derive(Resource, Clone, Default)]
struct Sample(Arc<Mutex<Option<f64>>>);

#[derive(Resource, Default)]
struct Enabled(bool);

#[derive(Resource)]
struct Timer {
    queries: QuerySet,
    resolve: Buffer,
    readback: Buffer,
    next: Instant,
    pending: Arc<AtomicBool>,
    sampling: bool,
}

pub fn install(app: &mut App) {
    let sample = Sample::default();
    app.insert_resource(sample.clone())
        .register_diagnostic(Diagnostic::new(GPU_FRAME).with_suffix("ms"))
        .add_systems(PreUpdate, publish);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .insert_resource(sample)
            .init_resource::<Enabled>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(RenderStartup, init)
            .add_systems(
                RenderGraph,
                (
                    begin.before(RenderGraphSystems::Begin),
                    end.after(RenderGraphSystems::Render)
                        .before(RenderGraphSystems::Submit),
                ),
            );
    }
}

fn extract(options: Extract<Res<Options>>, mut enabled: ResMut<Enabled>) {
    enabled.0 = options.performance;
}

fn init(world: &mut World) {
    let device = world.resource::<RenderDevice>().wgpu_device();
    if !device.features().contains(Features::TIMESTAMP_QUERY) {
        return;
    }
    let timer = Timer {
        queries: device.create_query_set(&QuerySetDescriptor {
            label: Some("frame timestamps"),
            ty: QueryType::Timestamp,
            count: 2,
        }),
        resolve: device.create_buffer(&BufferDescriptor {
            label: Some("resolve frame timestamps"),
            size: SAMPLE_BYTES,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
        readback: device.create_buffer(&BufferDescriptor {
            label: Some("read frame timestamps"),
            size: SAMPLE_BYTES,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }),
        next: Instant::now(),
        pending: Arc::default(),
        sampling: false,
    };
    world.insert_resource(timer);
}

fn mark(encoder: &mut CommandEncoder, queries: &QuerySet, index: u32) {
    drop(encoder.begin_compute_pass(&ComputePassDescriptor {
        label: Some("frame timestamp"),
        timestamp_writes: Some(ComputePassTimestampWrites {
            query_set: queries,
            beginning_of_pass_write_index: Some(index),
            end_of_pass_write_index: None,
        }),
    }));
}

fn begin(
    timer: Option<ResMut<Timer>>,
    device: Res<RenderDevice>,
    enabled: Res<Enabled>,
    mut buffers: ResMut<PendingCommandBuffers>,
) {
    let Some(mut timer) = timer else { return };
    let now = Instant::now();
    if !enabled.0 || timer.pending.load(Ordering::Relaxed) || now < timer.next {
        return;
    }
    timer.next = now + Duration::from_millis(250);
    timer.sampling = true;
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    mark(&mut encoder, &timer.queries, 0);
    buffers.push_encoder(encoder, "begin frame timing");
}

fn end(
    timer: Option<ResMut<Timer>>,
    device: Res<RenderDevice>,
    mut buffers: ResMut<PendingCommandBuffers>,
    queue: Res<RenderQueue>,
    sample: Res<Sample>,
) {
    let Some(mut timer) = timer else { return };
    if !std::mem::take(&mut timer.sampling) {
        return;
    }
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    mark(&mut encoder, &timer.queries, 1);
    encoder.resolve_query_set(&timer.queries, 0..2, &timer.resolve, 0);
    encoder.copy_buffer_to_buffer(&timer.resolve, 0, &timer.readback, 0, SAMPLE_BYTES);
    let period = queue.get_timestamp_period();
    let result_ms = sample.0.clone();
    let readback = timer.readback.clone();
    let pending = timer.pending.clone();
    pending.store(true, Ordering::Relaxed);
    encoder.map_buffer_on_submit(&timer.readback, MapMode::Read, .., move |result| {
        if result.is_ok()
            && let Ok(range) = readback.slice(..).get_mapped_range()
            && let ([start, end], []) = range.as_chunks::<8>()
            && let Ok(mut sample) = result_ms.lock()
        {
            *sample = elapsed_ms(*start, *end, period);
        }
        readback.unmap();
        pending.store(false, Ordering::Relaxed);
    });
    buffers.push_encoder(encoder, "end frame timing");
}

fn elapsed_ms(start: [u8; 8], end: [u8; 8], period_ns: f32) -> Option<f64> {
    let ticks = u64::from_le_bytes(end).checked_sub(u64::from_le_bytes(start))?;
    Some(ticks as f64 * f64::from(period_ns) / 1e6)
}

fn publish(sample: Res<Sample>, mut diagnostics: Diagnostics) {
    if let Some(ms) = sample.0.lock().ok().and_then(|mut value| value.take()) {
        diagnostics.add_measurement(&GPU_FRAME, || ms);
    }
}

#[test]
fn elapsed_uses_device_tick_period_and_rejects_reversed_timestamps() {
    let start = (1u64 << 60).to_le_bytes();
    let end = ((1u64 << 60) + 5_000_000).to_le_bytes();
    assert_eq!(elapsed_ms(start, end, 0.5), Some(2.5));
    assert_eq!(elapsed_ms(end, start, 1.), None);
}
