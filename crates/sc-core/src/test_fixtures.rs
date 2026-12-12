use std::io::Read;

pub fn decompress_json(compressed: &[u8], path: &str) -> Vec<u8> {
    let mut json = Vec::new();
    if let Err(error) = flate2::read::MultiGzDecoder::new(compressed).read_to_end(&mut json) {
        panic!("Could not decompress fixture {path}: {error}. Run git lfs pull.");
    }
    json
}

pub fn read_fixture(path: &str) -> Vec<u8> {
    let full = workspace_path(format!("tests/fixtures/{path}"));
    std::fs::read(&full).unwrap_or_else(|error| {
        panic!(
            "Could not read fixture {}: {error}. Run from workspace root or run git lfs pull.",
            full.display()
        )
    })
}

pub fn read_gz_fixture(path: &str) -> Vec<u8> {
    let compressed = read_fixture(&format!("{path}.gz"));
    decompress_json(&compressed, path)
}

pub fn read_fixture_str(path: &str) -> String {
    String::from_utf8(read_fixture(path))
        .unwrap_or_else(|error| panic!("Fixture {path} is not valid UTF-8: {error}"))
}

#[macro_export]
macro_rules! include_fixture_bytes {
    ($path:literal) => {{
        static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        BYTES
            .get_or_init(|| $crate::test_fixtures::read_fixture($path))
            .as_slice()
    }};
}

#[macro_export]
macro_rules! include_fixture_str {
    ($path:literal) => {{
        static TEXT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        TEXT.get_or_init(|| $crate::test_fixtures::read_fixture_str($path))
            .as_str()
    }};
}

#[macro_export]
macro_rules! include_json {
    ($path:literal) => {{
        static JSON: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        JSON.get_or_init(|| $crate::test_fixtures::read_gz_fixture($path))
            .as_slice()
    }};
}

pub fn workspace_path(relative: impl AsRef<std::path::Path>) -> std::path::PathBuf {
    let rel = relative.as_ref();
    if rel.exists() {
        return rel.to_path_buf();
    }
    if let Some(root) = option_env!("SC_WORKSPACE_ROOT") {
        let candidate = std::path::Path::new(root).join(rel);
        if candidate.exists() || candidate.parent().is_some_and(std::path::Path::exists) {
            return candidate;
        }
    }
    rel.to_path_buf()
}

pub use crate::{include_fixture_bytes, include_fixture_str, include_json};
