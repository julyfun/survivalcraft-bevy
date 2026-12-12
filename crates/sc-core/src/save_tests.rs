use super::*;
use serde::{
    Serialize, Serializer,
    ser::{Error, SerializeSeq},
};
struct Broken;
impl Serialize for Broken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(2))?;
        sequence.serialize_element("written only to temporary file")?;
        Err(S::Error::custom("controlled serialization failure"))
    }
}
#[test]
fn atomic_serialization_failure_preserves_old_bytes_and_cleans_partial_temp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.json");
    let old = b"original world bytes\n";
    fs::write(&path, old).unwrap();
    let error = write_atomic(&path, &Broken).unwrap_err();
    assert!(error.contains("controlled serialization failure"));
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    write_atomic(&path, &vec!["new complete world", "中文"]).unwrap();
    assert_eq!(
        serde_json::from_slice::<Vec<String>>(&fs::read(path).unwrap()).unwrap(),
        vec!["new complete world", "中文"]
    );
}
struct LargeBroken;
impl Serialize for LargeBroken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(2))?;
        sequence.serialize_element(&"buffer crossing 世界".repeat(10000))?;
        Err(S::Error::custom("failure after buffered data was written"))
    }
}
#[test]
fn atomic_buffer_crossing_failure_preserves_old_world_and_removes_partial_temp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.json");
    let old = b"previous complete world";
    fs::write(&path, old).unwrap();
    assert!(
        write_atomic(&path, &LargeBroken)
            .unwrap_err()
            .contains("failure after buffered data")
    );
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    let next = vec!["世界".repeat(100000), "complete".into()];
    write_atomic(&path, &next).unwrap();
    assert_eq!(fs::read(&path).unwrap(), serde_json::to_vec(&next).unwrap());
}
#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        os::windows::fs::OpenOptionsExt,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    fn deny_rename(path: &Path) -> fs::File {
        // FILE_SHARE_READ | FILE_SHARE_WRITE, deliberately without DELETE.
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(path)
            .unwrap()
    }
    struct Once {
        count: Arc<AtomicUsize>,
        body: String,
    }
    impl Serialize for Once {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            self.count.fetch_add(1, Ordering::SeqCst);
            s.serialize_str(&self.body)
        }
    }
    #[test]
    fn windows_atomic_save_real_transient_handles_recover_without_reserializing() {
        let mut cases = Vec::new();
        for bytes_api in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("world.json");
            let old = b"unchanged old snapshot";
            fs::write(&path, old).unwrap();
            let blocker = deny_rename(&path);
            // Execute the previous one-shot persist against the real handle.
            let mut one_shot = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            one_shot.write_all(b"replacement").unwrap();
            let failure = one_shot.persist(&path).unwrap_err();
            let os = failure.error.raw_os_error().unwrap();
            assert!(matches!(os, 5 | 32 | 33));
            drop(failure);
            assert_eq!(fs::read(&path).unwrap(), old);
            let release = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(90));
                drop(blocker);
            });
            let count = Arc::new(AtomicUsize::new(0));
            let value = Once {
                count: count.clone(),
                body: "snapshot-中文-".repeat(8192),
            };
            let encoded = serde_json::to_vec(&value.body).unwrap();
            let before = Instant::now();
            if bytes_api {
                write_bytes_atomic(&path, &encoded).unwrap();
            } else {
                write_atomic(&path, &value).unwrap();
            }
            let elapsed = before.elapsed();
            release.join().unwrap();
            assert!(elapsed >= Duration::from_millis(60) && elapsed < Duration::from_secs(3));
            assert_eq!(fs::read(&path).unwrap(), encoded);
            assert_eq!(count.load(Ordering::SeqCst), if bytes_api { 0 } else { 1 });
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            cases.push(serde_json::json!({"bytes_api":bytes_api,"old_one_shot_os_error":os,"replacement_complete":true,"serializer_calls":count.load(Ordering::SeqCst),"elapsed_ms":elapsed.as_millis()}));
        }
        fs::write(
            std::path::Path::new(env!("SC_WORKSPACE_ROOT"))
                .join("validation/atomic-save-transient-report.json"),
            serde_json::to_vec_pretty(&cases).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn windows_atomic_save_permanent_lock_times_out_without_destroying_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("world.json");
        let old = b"old authoritative world";
        fs::write(&path, old).unwrap();
        let blocker = deny_rename(&path);
        let before = Instant::now();
        let error = write_bytes_atomic(&path, b"new authoritative world").unwrap_err();
        let elapsed = before.elapsed();
        assert!(elapsed >= Duration::from_millis(500) && elapsed < Duration::from_secs(4));
        assert!(
            error.contains("Cannot atomically replace")
                && error.contains("world.json")
                && error.contains("os error")
        );
        assert_eq!(fs::read(&path).unwrap(), old);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        drop(blocker);
        write_bytes_atomic(&path, b"new authoritative world").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new authoritative world");
        let directory = dir.path().join("not-a-file");
        fs::create_dir(&directory).unwrap();
        let before = Instant::now();
        assert!(write_bytes_atomic(&directory, b"never delete directories").is_err());
        assert!(before.elapsed() < Duration::from_millis(400));
        assert!(directory.is_dir());
        fs::write(
            std::path::Path::new(env!("SC_WORKSPACE_ROOT"))
                .join("validation/atomic-save-permanent-report.json"),
            serde_json::to_vec_pretty(&serde_json::json!({"bounded_failure_ms":elapsed.as_millis(),"old_bytes_preserved":true,"temp_cleaned":true,"retry_after_release_succeeds":true,"directory_failure_is_immediate":true})).unwrap(),
        ).unwrap();
    }
}
