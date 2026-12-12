//! WebGPU permits timestamp writes at pass boundaries. Bracket Bevy's render
//! command buffers with empty compute passes, and map one sample at a time.
use sc_client::options::Options;
use bevy::{
    diagnostic::{Diagnostic, DiagnosticPath, Diagnostics, RegisterDiagnostic},
    platform::time::Instant,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        renderer::{PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems},
    },
};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use wgpu::{
    Buffer, BufferDescriptor, BufferUsages, CommandEncoder, CommandEncoderDescriptor,
    ComputePassDescriptor, ComputePassTimestampWrites, Features, MapMode, QuerySet,
    QuerySetDescriptor, QueryType,
};

const GPU_FRAME: DiagnosticPath = DiagnosticPath::const_new("render/web/elapsed_gpu");
const SAMPLE_BYTES: u64 = 16;

thread_local! {
    static GPU_MS: Cell<Option<f64>> = const { Cell::new(None) };
}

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
    app.register_diagnostic(Diagnostic::new(GPU_FRAME).with_suffix("ms"))
        .add_systems(PreUpdate, publish);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<Enabled>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(RenderStartup, init)
            .add_systems(
                RenderGraph,
                (
                    begin.in_set(RenderGraphSystems::Begin),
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
) {
    let Some(mut timer) = timer else { return };
    if !std::mem::take(&mut timer.sampling) {
        return;
    }
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    mark(&mut encoder, &timer.queries, 1);
    encoder.resolve_query_set(&timer.queries, 0..2, &timer.resolve, 0);
    encoder.copy_buffer_to_buffer(&timer.resolve, 0, &timer.readback, 0, SAMPLE_BYTES);
    let readback = timer.readback.clone();
    let pending = timer.pending.clone();
    pending.store(true, Ordering::Relaxed);
    encoder.map_buffer_on_submit(&timer.readback, MapMode::Read, .., move |result| {
        if result.is_ok()
            && let Ok(range) = readback.slice(..).get_mapped_range()
            && let Ok(bytes) = <[u8; 16]>::try_from(&range[..])
        {
            let (timestamps, _) = bytes.as_chunks::<8>();
            let ns =
                u64::from_le_bytes(timestamps[1]).checked_sub(u64::from_le_bytes(timestamps[0]));
            // WebGPU specifies one nanosecond per timestamp tick.
            GPU_MS.set(ns.map(|ns| ns as f64 / 1e6));
        }
        readback.unmap();
        pending.store(false, Ordering::Relaxed);
    });
    buffers.push_encoder(encoder, "end frame timing");
}

fn publish(mut diagnostics: Diagnostics) {
    if let Some(ms) = GPU_MS.take() {
        diagnostics.add_measurement(&GPU_FRAME, || ms);
    }
}
