//! Authoritative sign contents. URLs are stored as plain text.
use serde::{Deserialize, Serialize};

pub const LINE_LEN: usize = 16;
pub const URL_LEN: usize = 256;

pub fn field_character(c: char) -> bool {
    !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}')
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignData {
    pub lines: [String; 4],
    pub colors: [[u8; 3]; 4],
    pub url: String,
}

impl SignData {
    pub fn valid(&self) -> bool {
        let field = |s: &str, limit| s.chars().count() <= limit && s.chars().all(field_character);
        self.lines.iter().all(|line| field(line, LINE_LEN)) && field(&self.url, URL_LEN)
    }

    pub fn is_empty(&self) -> bool {
        self.url.trim().is_empty() && self.lines.iter().all(|line| line.trim().is_empty())
    }
}

#[test]
fn field_limits_count_characters_and_keep_each_row_on_one_line() {
    let mut sign = SignData::default();
    sign.lines[0] = "北".repeat(LINE_LEN);
    sign.url = "a".repeat(URL_LEN);
    assert!(sign.valid());
    sign.url.push('a');
    assert!(!sign.valid());
    sign.url.clear();
    for c in ['\n', '\r', '\u{2028}', '\u{2029}'] {
        sign.lines[1] = format!("a{c}b");
        assert!(!sign.valid());
    }
}
