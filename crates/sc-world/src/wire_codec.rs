const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(n & 63) as usize] as char);
        }
    }
    out
}

fn decode_sextet(b: u8) -> Result<u32, String> {
    match b {
        b'A'..=b'Z' => Ok(u32::from(b - b'A')),
        b'a'..=b'z' => Ok(u32::from(b - b'a' + 26)),
        b'0'..=b'9' => Ok(u32::from(b - b'0' + 52)),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err("Invalid base64 byte".into()),
    }
}

pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    if bytes.len() % 4 == 1 {
        return Err("Invalid base64 length".into());
    }
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    for chunk in bytes.chunks(4) {
        let a = decode_sextet(chunk[0])?;
        let b = decode_sextet(chunk[1])?;
        out.push(((a << 2) | (b >> 4)) as u8);
        if let Some(&c_byte) = chunk.get(2) {
            let c = decode_sextet(c_byte)?;
            out.push((((b & 15) << 4) | (c >> 2)) as u8);
            if let Some(&d_byte) = chunk.get(3) {
                let d = decode_sextet(d_byte)?;
                out.push((((c & 3) << 6) | d) as u8);
            } else if c & 3 != 0 {
                return Err("Invalid base64 padding bits".into());
            }
        } else if b & 15 != 0 {
            return Err("Invalid base64 padding bits".into());
        }
    }
    Ok(out)
}

pub fn write_varint(out: &mut Vec<u8>, value: impl Into<u64>) {
    let mut value = value.into();
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub fn read_varint<T: TryFrom<u64>>(bytes: &mut &[u8]) -> Result<T, String> {
    let mut result = 0;
    for shift in (0..64).step_by(7) {
        let byte = bytes.split_off_first().ok_or("Truncated varint")?;
        if shift == 63 && *byte > 1 {
            break;
        }
        result |= u64::from(byte & 127) << shift;
        if *byte < 128 {
            if shift != 0 && *byte == 0 {
                return Err("Overlong varint".into());
            }
            return T::try_from(result).map_err(|_| "Varint overflow".into());
        }
    }
    Err("Varint overflow".into())
}

pub fn write_zigzag(out: &mut Vec<u8>, value: i64) {
    write_varint(out, ((value << 1) ^ (value >> 63)) as u64);
}

pub fn read_zigzag(bytes: &mut &[u8]) -> Result<i64, String> {
    let n: u64 = read_varint(bytes)?;
    Ok(((n >> 1) as i64) ^ -((n & 1) as i64))
}
