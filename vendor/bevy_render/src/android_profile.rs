use core::{
    ffi::{CStr, c_char},
    sync::atomic::{AtomicBool, Ordering},
};

static EXTRA_SUBMIT: AtomicBool = AtomicBool::new(false);

pub fn set_extra_submit(enabled: bool) {
    EXTRA_SUBMIT.store(enabled, Ordering::Relaxed);
}

pub(crate) fn extra_submit() -> bool {
    EXTRA_SUBMIT.load(Ordering::Relaxed)
}

#[link(name = "android")]
unsafe extern "C" {
    fn ATrace_isEnabled() -> bool;
    fn ATrace_beginSection(name: *const c_char);
    fn ATrace_endSection();
}

pub struct Section(bool);

impl Section {
    pub fn enter(name: &'static CStr) -> Self {
        // Android requires a null-terminated name and balanced sections on the calling thread.
        let enabled = unsafe { ATrace_isEnabled() };
        if enabled {
            unsafe { ATrace_beginSection(name.as_ptr()) };
        }
        Self(enabled)
    }
}

impl Drop for Section {
    fn drop(&mut self) {
        if self.0 {
            unsafe { ATrace_endSection() };
        }
    }
}
