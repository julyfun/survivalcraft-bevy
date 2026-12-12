use bevy::render::renderer::RenderDevice;

#[derive(Default)]
pub(super) struct Usage {
    pub(super) cpu: Option<u64>,
    pub(super) gpu: Option<u64>,
    next_sample: f64,
}

impl Usage {
    pub(super) fn sample(&mut self, now: f64, device: Option<&RenderDevice>) {
        if now >= self.next_sample {
            self.next_sample = now + 1.;
            self.cpu = cpu_bytes();
            self.gpu = device.and_then(gpu_bytes);
        }
    }
}

pub(super) fn label(bytes: Option<u64>) -> String {
    const BYTES_PER_MIB: f64 = 1_048_576.;
    bytes.map_or_else(
        || "-MB".into(),
        |n| format!("{:.0}MB", n as f64 / BYTES_PER_MIB),
    )
}

fn gpu_bytes(device: &RenderDevice) -> Option<u64> {
    let device = device.wgpu_device();
    #[cfg(target_os = "macos")]
    {
        use objc2_metal::MTLDevice;
        // Only query the Metal device while the HAL guard is held.
        if let Some(metal) = unsafe { device.as_hal::<wgpu::hal::api::Metal>() } {
            return Some(metal.raw_device().currentAllocatedSize() as u64);
        }
    }
    device
        .generate_allocator_report()
        .map(|report| report.total_allocated_bytes)
}

#[cfg(any(target_os = "android", target_os = "linux"))]
fn cpu_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    Some(kb * 1024)
}

#[cfg(windows)]
fn cpu_bytes() -> Option<u64> {
    use windows_sys::Win32::System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };

    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // The pseudo-handle refers to this process, and the counter buffer is writable.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    (ok != 0).then_some(counters.WorkingSetSize as u64)
}

#[cfg(target_os = "macos")]
fn cpu_bytes() -> Option<u64> {
    let size = size_of::<libc::proc_taskinfo>() as i32;
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    // proc_pidinfo fills the struct on success. Only read it after a full write.
    unsafe {
        (libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        ) == size)
            .then(|| info.assume_init().pti_resident_size)
    }
}

#[cfg(target_arch = "wasm32")]
fn cpu_bytes() -> Option<u64> {
    Some(core::arch::wasm32::memory_size::<0>() as u64 * 65_536)
}

#[cfg(not(any(
    windows,
    target_os = "android",
    target_os = "linux",
    target_os = "macos",
    target_arch = "wasm32"
)))]
fn cpu_bytes() -> Option<u64> {
    None
}
