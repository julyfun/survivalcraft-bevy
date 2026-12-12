use super::{MAGIC, Part, Path, Plan};
use std::{
    fs,
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
};

pub struct File(fs::File);

impl File {
    pub fn open(directory: &Path, name: &str) -> Result<Self, String> {
        let path = directory.join(name);
        let mut file = fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut magic = [0; 4];
        file.read_exact(&mut magic).map_err(message)?;
        if &magic != MAGIC {
            return Err(format!(
                "Invalid terrain region format in {}",
                path.display()
            ));
        }
        Ok(Self(file))
    }

    pub(super) fn read(&mut self, offset: u32, size: u32) -> Result<Vec<u8>, String> {
        self.0
            .seek(SeekFrom::Start(offset.into()))
            .map_err(message)?;
        let mut bytes = vec![0; size as usize];
        self.0.read_exact(&mut bytes).map_err(message)?;
        Ok(bytes)
    }

    pub(super) fn append_position(&self, live: u64) -> Result<Option<u32>, String> {
        let size = self.0.metadata().map_err(message)?.len();
        // Compact by rewriting only when the unreferenced records are significant.
        Ok((size <= live * 2 + 4 * 1024 * 1024).then_some(size as u32))
    }
}

impl Plan {
    pub(super) fn write(
        self,
        directory: &Path,
        name: &str,
        mut previous: Option<&mut File>,
    ) -> Result<(), String> {
        fs::create_dir_all(directory).map_err(message)?;
        let path = directory.join(name);
        if let Some(offset) = self.append_at {
            let file = fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .map_err(message)?;
            if file.metadata().map_err(message)?.len() != u64::from(offset) {
                return Err(format!(
                    "Terrain region changed during save: {}",
                    path.display()
                ));
            }
            let mut writer = BufWriter::with_capacity(64 * 1024, file);
            for part in self.parts {
                let Part::Cells(cells) = part else {
                    return Err("Invalid terrain append plan".into());
                };
                writer.write_all(&cells).map_err(message)?;
            }
            writer.write_all(&self.header).map_err(message)?;
            writer.flush().map_err(message)?;
            return writer.get_ref().sync_all().map_err(message);
        }
        let file = fs::File::create_new(&path).map_err(message)?;
        let result = (|| {
            let mut writer = BufWriter::with_capacity(64 * 1024, file);
            writer.write_all(&self.header).map_err(message)?;
            for part in self.parts {
                match part {
                    Part::Cells(cells) => writer.write_all(&cells).map_err(message)?,
                    Part::Copy(entry) => {
                        let previous =
                            previous.as_mut().ok_or("Missing previous terrain region")?;
                        previous
                            .0
                            .seek(SeekFrom::Start(entry.offset.into()))
                            .map_err(message)?;
                        if io::copy(&mut (&mut previous.0).take(entry.size.into()), &mut writer)
                            .map_err(message)?
                            != u64::from(entry.size)
                        {
                            return Err("Truncated terrain chunk".into());
                        }
                    }
                }
            }
            writer.flush().map_err(message)?;
            writer.get_ref().sync_all().map_err(message)
        })();
        if result.is_err() {
            remove(directory, name);
        }
        result
    }
}

pub(super) fn remove(directory: &Path, name: &str) {
    if let Err(error) = fs::remove_file(directory.join(name))
        && error.kind() != io::ErrorKind::NotFound
    {
        bevy::log::warn!("Could not remove retired terrain region {name}: {error}");
    }
}

pub fn sync_directory(directory: &Path) -> Result<(), String> {
    #[cfg(unix)]
    fs::File::open(directory)
        .and_then(|file| file.sync_all())
        .map_err(message)?;
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
}

fn message(error: io::Error) -> String {
    error.to_string()
}
