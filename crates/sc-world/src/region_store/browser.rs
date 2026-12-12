use super::{MAGIC, Part, Path, Plan};
use js_sys::{Array, Uint8Array};
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = readWorldRegion)]
    fn read_region(name: &str, offset: u32, size: u32) -> Result<Vec<u8>, JsValue>;
    #[wasm_bindgen(catch, js_name = sliceWorldRegion)]
    fn slice_region(name: &str, offset: u32, size: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = stageWorldRegion)]
    fn stage_region(name: &str, parts: &Array) -> Result<(), JsValue>;
    #[wasm_bindgen(js_name = discardStagedWorldRegion)]
    fn discard_region(name: &str);
}

pub struct File(String);

impl File {
    pub fn open(_: &Path, name: &str) -> Result<Self, String> {
        let mut file = Self(name.to_owned());
        if file.read(0, 4)? != MAGIC {
            return Err(format!("Invalid terrain region format in {name}"));
        }
        Ok(file)
    }

    pub(super) fn read(&mut self, offset: u32, size: u32) -> Result<Vec<u8>, String> {
        let bytes = read_region(&self.0, offset, size).map_err(message)?;
        if bytes.len() != size as usize {
            return Err("Truncated terrain chunk".into());
        }
        Ok(bytes)
    }

    pub(super) fn append_position(&self, _: u64) -> Result<Option<u32>, String> {
        // User-selected directories have asynchronous replacement, not sync append handles.
        Ok(None)
    }
}

impl Plan {
    pub(super) fn write(
        self,
        _: &Path,
        name: &str,
        previous: Option<&mut File>,
    ) -> Result<(), String> {
        let parts = Array::new();
        parts.push(&Uint8Array::from(self.header.as_slice()));
        for part in self.parts {
            match part {
                Part::Cells(cells) => parts.push(&Uint8Array::from(cells.as_slice())),
                Part::Copy(entry) => {
                    let previous = previous.as_ref().ok_or("Missing previous terrain region")?;
                    parts.push(
                        &slice_region(&previous.0, entry.offset, entry.size).map_err(message)?,
                    )
                }
            };
        }
        stage_region(name, &parts).map_err(message)
    }
}

pub(super) fn remove(_: &Path, name: &str) {
    discard_region(name);
}

pub fn sync_directory(_: &Path) -> Result<(), String> {
    Ok(())
}

fn message(error: JsValue) -> String {
    js_sys::JsString::from(error).into()
}
