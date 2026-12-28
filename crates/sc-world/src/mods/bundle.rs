use super::*;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::io::{Read, Write};

pub(super) const ARCHIVE_MAGIC: &[u8; 4] = b"SCM1";

pub fn pack_client_bundle(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let client_entries: Vec<_> = files
        .iter()
        .filter(|(rel, _)| rel.as_str() != "server.wasm")
        .collect();
    if client_entries.len() > MAX_MOD_FILES {
        return Err(format!("Mod bundle exceeds file limit ({MAX_MOD_FILES})"));
    }
    let mut raw = Vec::new();
    raw.extend_from_slice(ARCHIVE_MAGIC);
    raw.extend_from_slice(&(client_entries.len() as u32).to_le_bytes());
    for (rel, data) in client_entries {
        if is_wasm_path(rel) || !valid_rel_path(rel) {
            return Err(format!("Disallowed entry in client mod bundle: '{rel}'"));
        }
        let path_bytes = rel.as_bytes();
        let path_len = u16::try_from(path_bytes.len())
            .map_err(|_| "Mod entry path too long".to_owned())?;
        let data_len =
            u32::try_from(data.len()).map_err(|_| "Mod entry data too large".to_owned())?;
        raw.extend_from_slice(&path_len.to_le_bytes());
        raw.extend_from_slice(path_bytes);
        raw.extend_from_slice(&data_len.to_le_bytes());
        raw.extend_from_slice(data);
        if raw.len() > MAX_MOD_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Mod bundle exceeds uncompressed limit ({MAX_MOD_UNCOMPRESSED_BYTES} bytes)"
            ));
        }
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;
    if compressed.len() > MAX_MOD_COMPRESSED_BYTES {
        return Err(format!(
            "Mod bundle exceeds compressed limit ({MAX_MOD_COMPRESSED_BYTES} bytes)"
        ));
    }
    Ok(compressed)
}

fn take_bytes<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], String> {
    if input.len() < len {
        return Err("Truncated mod bundle".into());
    }
    let (head, tail) = input.split_at(len);
    *input = tail;
    Ok(head)
}

pub(super) fn unpack_entries(compressed: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if compressed.len() > MAX_MOD_COMPRESSED_BYTES {
        return Err(format!(
            "Mod bundle exceeds compressed limit ({MAX_MOD_COMPRESSED_BYTES} bytes)"
        ));
    }
    let mut raw = Vec::new();
    GzDecoder::new(compressed)
        .take((MAX_MOD_UNCOMPRESSED_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| format!("Invalid gzip mod bundle: {e}"))?;
    if raw.len() > MAX_MOD_UNCOMPRESSED_BYTES {
        return Err(format!(
            "Mod bundle exceeds uncompressed limit ({MAX_MOD_UNCOMPRESSED_BYTES} bytes)"
        ));
    }
    let mut input = raw.as_slice();
    if take_bytes(&mut input, 4)? != ARCHIVE_MAGIC {
        return Err("Invalid mod bundle magic".into());
    }
    let count_bytes: [u8; 4] = take_bytes(&mut input, 4)?
        .try_into()
        .map_err(|_| "Truncated mod bundle count".to_owned())?;
    let count = u32::from_le_bytes(count_bytes) as usize;
    if count > MAX_MOD_FILES {
        return Err(format!("Mod bundle exceeds file limit ({MAX_MOD_FILES})"));
    }
    let mut files = BTreeMap::new();
    let mut previous: Option<String> = None;
    for _ in 0..count {
        let plen_bytes: [u8; 2] = take_bytes(&mut input, 2)?
            .try_into()
            .map_err(|_| "Truncated mod entry path length".to_owned())?;
        let plen = u16::from_le_bytes(plen_bytes) as usize;
        let path_str = std::str::from_utf8(take_bytes(&mut input, plen)?)
            .map_err(|_| "Non-UTF-8 path in mod bundle".to_owned())?
            .to_owned();
        if !valid_rel_path(&path_str) || is_wasm_path(&path_str) {
            return Err(format!("Disallowed path in mod bundle: '{path_str}'"));
        }
        if previous.as_deref().is_some_and(|prev| prev >= path_str.as_str()) {
            return Err("Mod bundle paths must be strictly sorted and unique".into());
        }
        let dlen_bytes: [u8; 4] = take_bytes(&mut input, 4)?
            .try_into()
            .map_err(|_| "Truncated mod entry length".to_owned())?;
        let dlen = u32::from_le_bytes(dlen_bytes) as usize;
        let data = take_bytes(&mut input, dlen)?.to_vec();
        previous = Some(path_str.clone());
        files.insert(path_str, data);
    }
    if !input.is_empty() {
        return Err("Trailing bytes in mod bundle".into());
    }
    Ok(files)
}
