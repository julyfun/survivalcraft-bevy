use super::EditResult;
use std::ffi::{CStr, CString, c_char};
use std::sync::Mutex;

// A dismissed editor may still have a callback queued on the UIKit thread.
static REPLY: Mutex<(u64, Option<EditResult>)> = Mutex::new((0, None));

unsafe extern "C" {
    fn sc_text_open(
        id: u64,
        label: *const c_char,
        value: *const c_char,
        password: bool,
        ok: *const c_char,
        complete: extern "C" fn(u64, *const c_char),
    );
    fn sc_text_dismiss();
    fn sc_copy_text(text: *const c_char);
}

extern "C" fn complete(id: u64, text: *const c_char) {
    let Ok(mut reply) = REPLY.lock() else { return };
    if reply.0 == id && reply.1.is_none() {
        reply.1 = Some(if text.is_null() {
            EditResult::Cancel
        } else {
            // NSString keeps the UTF-8 buffer alive for the duration of the callback.
            EditResult::Commit(
                unsafe { CStr::from_ptr(text) }
                    .to_string_lossy()
                    .into_owned(),
            )
        });
    }
}

fn reset_reply() -> Option<u64> {
    let mut reply = REPLY.lock().ok()?;
    *reply = (reply.0.wrapping_add(1), None);
    Some(reply.0)
}

pub fn open(label: &str, value: &str, password: bool, ok: &str, _: &str) -> bool {
    let [Ok(label), Ok(value), Ok(ok)] = [label, value, ok].map(CString::new) else {
        return false;
    };
    let Some(id) = reset_reply() else {
        return false;
    };
    // UIKit copies the strings before dispatching to the main queue.
    unsafe {
        sc_text_open(
            id,
            label.as_ptr(),
            value.as_ptr(),
            password,
            ok.as_ptr(),
            complete,
        )
    };
    true
}

pub fn take() -> Option<EditResult> {
    REPLY.lock().ok()?.1.take()
}

pub fn dismiss() {
    reset_reply();
    unsafe { sc_text_dismiss() };
}

pub fn copy_text(text: &str) -> bool {
    let Ok(value) = CString::new(text) else {
        return false;
    };
    unsafe { sc_copy_text(value.as_ptr()) };
    true
}
