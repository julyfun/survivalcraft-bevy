//! Bracket the frame with pass timestamps and map at most one result at a time.
use super::{Enabled, RenderGraph, RenderGraphSystems, Sample};
use bevy::{
    platform::time::Instant,
    prelude::*,
    render::{
        RenderStartup,
        renderer::{PendingCommandBuffers, RenderDevice, RenderQueue},
    },
};
use std::{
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

const SAMPLE_BYTES: u64 = 16;

#[derive(Resource)]
struct Timer {
    queries: QuerySet,
    resolve: Buffer,
    readback: Buffer,
    next: Instant,
    pending: Arc<AtomicBool>,
    sampling: bool,
}

pub(super) fn install(render: &mut SubApp) {
    render.add_systems(RenderStartup, init).add_systems(
        RenderGraph,
        (
            begin.before(RenderGraphSystems::Begin),
            end.after(RenderGraphSystems::Render)
                .before(RenderGraphSystems::Submit),
        ),
    );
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
    let output = sample.0.clone();
    let readback = timer.readback.clone();
    let pending = timer.pending.clone();
    pending.store(true, Ordering::Relaxed);
    encoder.map_buffer_on_submit(&timer.readback, MapMode::Read, .., move |result| {
        if result.is_ok()
            && let Ok(range) = readback.slice(..).get_mapped_range()
            && let ([start, end], []) = range.as_chunks::<8>()
            && let Some(ns) = elapsed_ns(*start, *end, period)
        {
            output.store(ns, Ordering::Relaxed);
        }
        readback.unmap();
        pending.store(false, Ordering::Relaxed);
    });
    buffers.push_encoder(encoder, "end frame timing");
}

fn elapsed_ns(start: [u8; 8], end: [u8; 8], period_ns: f32) -> Option<u64> {
    let ticks = u64::from_le_bytes(end).checked_sub(u64::from_le_bytes(start))?;
    let ns = ticks as f64 * f64::from(period_ns);
    (ns.is_finite() && ns >= 1.).then_some(ns as u64)
}

#[test]
fn elapsed_uses_device_tick_period_and_rejects_reversed_timestamps() {
    let start = (1u64 << 60).to_le_bytes();
    let end = ((1u64 << 60) + 5_000_000).to_le_bytes();
    assert_eq!(elapsed_ns(start, end, 0.5), Some(2_500_000));
    assert_eq!(elapsed_ns(end, start, 1.), None);
    assert_eq!(elapsed_ns(start, start, 1.), None);
    assert_eq!(elapsed_ns(start, end, 0.), None);
}
