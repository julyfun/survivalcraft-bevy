//! Single-precision custom decimal text formatting; never used to alter simulation.
pub fn fixed(v: f32, decimals: usize) -> String {
    if v.is_infinite() {
        return "Infinity".into();
    }
    let scientific = format!("{v:.6e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    let Ok(exponent) = exponent.parse::<i32>() else {
        return scientific;
    };
    let mut point = exponent + 1;
    if point <= 0 {
        digits.splice(0..0, std::iter::repeat_n(b'0', (1 - point) as usize));
        point = 1;
    }
    let keep = point as usize + decimals;
    digits.resize(digits.len().max(keep + 1), b'0');
    let round_up = digits[keep] >= b'5';
    digits.truncate(keep);
    if round_up {
        let mut carry = true;
        for d in digits.iter_mut().rev() {
            if *d == b'9' {
                *d = b'0';
            } else {
                *d += 1;
                carry = false;
                break;
            }
        }
        if carry {
            digits.insert(0, b'1');
            point += 1;
        }
    }
    if decimals > 0 {
        digits.insert(point as usize, b'.');
    }
    if mantissa.starts_with('-') {
        digits.insert(0, b'-');
    }
    digits.into_iter().map(char::from).collect()
}
