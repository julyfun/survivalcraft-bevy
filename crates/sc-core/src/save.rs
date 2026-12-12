//! Atomic server saves and client identity credentials. Client never writes simulation state.
use serde::Serialize;
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};
#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;

// Windows readers (including indexers) may briefly omit FILE_SHARE_DELETE.
// Retain the same fully serialized/synced temporary file across rename attempts.
// Never delete/truncate the destination as a fallback.
fn persist(mut temporary: tempfile::NamedTempFile, path: &Path) -> Result<(), String> {
    let started = Instant::now();
    let mut attempts = 0;
    loop {
        attempts += 1;
        match temporary.persist(path) {
            Ok(_) => return Ok(()),
            Err(error) => {
                let elapsed = started.elapsed();
                if let Some(delay) = retry_delay(&error.error, path, elapsed) {
                    temporary = error.file;
                    std::thread::sleep(delay);
                } else {
                    return Err(format!(
                        "Cannot atomically replace {} after {attempts} attempt(s) ({} ms): {}",
                        path.display(),
                        elapsed.as_millis(),
                        error.error
                    ));
                }
            }
        }
    }
}
#[cfg(windows)]
fn retry_delay(error: &io::Error, path: &Path, elapsed: Duration) -> Option<Duration> {
    const WINDOW: Duration = Duration::from_millis(500);
    const STEP: Duration = Duration::from_millis(20);
    if !matches!(error.raw_os_error(), Some(5 | 32 | 33)) || elapsed >= WINDOW {
        return None;
    }
    // These are permanent, recognizable causes of AccessDenied. Other ACL
    // failures still terminate within the same bounded retry window.
    if path
        .metadata()
        .is_ok_and(|m| m.is_dir() || m.permissions().readonly())
    {
        return None;
    }
    Some((WINDOW - elapsed).min(STEP))
}
#[cfg(not(windows))]
fn retry_delay(_error: &io::Error, _path: &Path, _elapsed: Duration) -> Option<Duration> {
    None
}
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("Missing save directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.flush())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    persist(tmp, path)
}
pub fn write_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let dir = path.parent().ok_or("Missing save directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    {
        // JSON emits many tiny tokens. Bound memory while avoiding a filesystem
        // write per token; the exact serialized stream and persist retries stay
        // unchanged. Flush errors must abort before syncing or replacing saves.
        let mut writer = io::BufWriter::with_capacity(64 * 1024, &mut tmp);
        serde_json::to_writer(&mut writer, value).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
    }
    tmp.flush()
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    persist(tmp, path)
}

pub struct WorldLock {
    pub path: std::path::PathBuf,
    _file: std::fs::File,
}
impl WorldLock {
    pub fn verify(&self, save: &std::path::Path) -> Result<(), String> {
        let parent = save
            .parent()
            .ok_or("Missing save directory")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if parent.join(save.file_name().ok_or("Missing save name")?) != self.path {
            return Err("World lock does not belong to this save".into());
        }
        Ok(())
    }
    pub fn acquire(save: &std::path::Path) -> Result<Self, String> {
        let parent = save.parent().ok_or("Missing save directory")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let path = parent
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(save.file_name().ok_or("Missing save name")?);
        let file = std::fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        #[cfg(target_os = "android")]
        let result = {
            use std::os::fd::AsRawFd;
            // Rust's File::try_lock does not call flock on Android.
            // SAFETY: file owns the live descriptor and keeps it open for the lease.
            let status = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if status == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        };
        #[cfg(not(target_os = "android"))]
        let result = file.try_lock().map_err(std::io::Error::from);
        match result {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                return Err("World is already open by another server".into());
            }
            Err(error) => return Err(format!("Cannot lock world {}: {error}", path.display())),
        }
        Ok(Self { path, _file: file })
    }
}
