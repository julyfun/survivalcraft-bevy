//! Shared error handling for native validation captures.
use bevy::prelude::*;
use serde::Serialize;
use std::{fmt::Display, path::Path};

pub(crate) fn fail(exit: &mut MessageWriter<AppExit>, error: impl Display) {
    error!("{error}");
    exit.write(AppExit::error());
}

pub(crate) type ProbeClock<'w> = (Res<'w, Time<Real>>, Res<'w, crate::Session>);

pub(crate) fn scene_ready(game: &crate::Session) -> bool {
    game.started && game.playing && game.page != crate::Page::Loading
}

pub(crate) fn require_option<T>(
    exit: &mut MessageWriter<AppExit>,
    context: impl Display,
    value: Option<T>,
) -> Option<T> {
    if value.is_none() {
        fail(exit, context);
    }
    value
}

pub(crate) fn timestamp_nanos() -> u128 {
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static FALLBACK_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    SystemTime::now().duration_since(UNIX_EPOCH).map_or_else(
        |_| {
            u128::from(std::process::id()) << 64
                | u128::from(FALLBACK_SEQUENCE.fetch_add(1, Ordering::Relaxed))
        },
        |duration| duration.as_nanos(),
    )
}

pub(crate) fn require_result<T>(
    exit: &mut MessageWriter<AppExit>,
    context: impl Display,
    result: Result<T, impl Display>,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            fail(exit, format_args!("{context}: {error}"));
            None
        }
    }
}

pub(crate) fn gzip_fixture<T: serde::de::DeserializeOwned>(
    cache: &'static std::sync::OnceLock<Result<T, String>>,
    name: &str,
    source: &'static [u8],
) -> Result<&'static T, &'static str> {
    cache
        .get_or_init(|| {
            serde_json::from_reader(flate2::read::GzDecoder::new(source))
                .map_err(|error| format!("Cannot decode {name}: {error}"))
        })
        .as_ref()
        .map_err(String::as_str)
}

pub(crate) fn read_report<T: serde::de::DeserializeOwned>(
    exit: &mut MessageWriter<AppExit>,
    path: impl AsRef<Path>,
) -> Option<T> {
    let path = path.as_ref();
    let contents = require_result(
        exit,
        format_args!("Cannot read capture report {}", path.display()),
        std::fs::read(path),
    )?;
    require_result(
        exit,
        format_args!("Cannot decode capture report {}", path.display()),
        serde_json::from_slice(&contents),
    )
}
fn report(
    exit: &mut MessageWriter<AppExit>,
    path: &Path,
    value: &impl Serialize,
    newline: bool,
) -> bool {
    let result = (|| {
        let mut bytes = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
        if newline {
            bytes.push(b'\n');
        }
        crate::save::write_bytes_atomic(path, &bytes)
    })();
    if let Err(error) = result {
        fail(
            exit,
            format_args!("Cannot write capture report {}: {error}", path.display()),
        );
        return false;
    }
    true
}

pub(crate) fn json(
    exit: &mut MessageWriter<AppExit>,
    path: impl AsRef<Path>,
    value: &impl Serialize,
) -> bool {
    report(exit, path.as_ref(), value, false)
}

pub(crate) fn json_line(
    exit: &mut MessageWriter<AppExit>,
    path: impl AsRef<Path>,
    value: &impl Serialize,
) -> bool {
    report(exit, path.as_ref(), value, true)
}

pub(crate) fn screenshot(
    exit: &mut MessageWriter<AppExit>,
    path: impl AsRef<Path>,
    image: &Image,
) -> bool {
    let path = path.as_ref();
    let result = image
        .clone()
        .try_into_dynamic()
        .map_err(|error| error.to_string())
        .and_then(|image| image.save(path).map_err(|error| error.to_string()));
    if let Err(error) = result {
        fail(
            exit,
            format_args!("Cannot save screenshot {}: {error}", path.display()),
        );
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn report_preserves_trailing_newline_and_signals_a_write_failure() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("capture.json");
        let report = serde_json::json!({"frame": 3});
        let mut world = World::new();
        world.init_resource::<Messages<AppExit>>();
        let output = path.clone();
        let contents = report.clone();
        assert!(
            world
                .run_system_once(move |mut exit: MessageWriter<AppExit>| {
                    json_line(&mut exit, &output, &contents)
                })
                .unwrap()
        );
        let mut expected = serde_json::to_vec_pretty(&report).unwrap();
        expected.push(b'\n');
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        assert!(world.resource::<Messages<AppExit>>().is_empty());

        let invalid_path = path.join("nested.json");
        assert!(
            !world
                .run_system_once(move |mut exit: MessageWriter<AppExit>| {
                    json(&mut exit, &invalid_path, &report)
                })
                .unwrap()
        );
        let messages = world.resource::<Messages<AppExit>>();
        assert!(messages.get_cursor().read(messages).any(AppExit::is_error));
        assert_eq!(std::fs::read(path).unwrap(), expected);
    }
}
