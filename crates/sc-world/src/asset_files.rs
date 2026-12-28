use std::{
    io,
    path::{Path, PathBuf},
};

#[cfg(target_os = "android")]
pub fn find_assets() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(PathBuf::new())
}

#[cfg(not(target_os = "android"))]
pub fn find_assets() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(path) = std::env::var_os("SC_ASSETS") {
        return Ok(PathBuf::from(path).canonicalize()?);
    }
    let mut locations = vec![std::env::current_dir()?.join("assets")];
    if let Some(path) = std::env::current_exe()?.parent() {
        locations.push(path.join("assets"));
    }
    locations.push(PathBuf::from(env!("SC_WORKSPACE_ROOT")).join("assets"));
    locations
        .into_iter()
        .find(|path| path.join("imported/BlocksData.txt").is_file())
        .ok_or_else(|| {
            "Missing original game assets. Run tools/import_content.py (see README).".into()
        })
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    #[cfg(target_os = "android")]
    if path.is_relative() {
        let name = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())?;
        let app = bevy::android::ANDROID_APP
            .get()
            .ok_or_else(|| io::Error::other("Android activity is unavailable"))?;
        let mut asset = app.asset_manager().open(&name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("APK asset {}", path.display()),
            )
        })?;
        return asset.buffer().map(<[u8]>::to_vec);
    }
    if path.is_relative() && !path.exists() {
        let workspace_path = Path::new(env!("SC_WORKSPACE_ROOT")).join(path);
        if workspace_path.exists() {
            return std::fs::read(workspace_path);
        }
    }
    std::fs::read(path)
}

pub fn read_text(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
