//! Shared chat grammar, validation, formatting, fade constants, and token-bucket rate limiter.
use crate::{protocol::ChatScope, server_management::valid_name};

pub const MAX_CHARS: usize = 200;
pub const BUBBLE_MAX_CHARS: usize = 48;
pub const HISTORY_CAP: usize = 200;
pub const DISPLAY_DURATION: f32 = 6.0;
pub const FADE_SECS: f32 = 1.0;
pub const RATE_BURST: f64 = 3.0;
pub const RATE_REFILL_SECS: f64 = 1.5;
pub const REJECT_COOLDOWN_SECS: f64 = 0.5;

/// Replaces line breaks with spaces, strips control characters, then trims.
pub fn sanitize_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push(' ');
        } else if c == '\n' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

pub fn validate_text(raw: &str) -> Result<String, &'static str> {
    let text = sanitize_text(raw);
    if text.is_empty() {
        return Err("chat:empty");
    }
    if text.chars().count() > MAX_CHARS {
        return Err("chat:too_long");
    }
    Ok(text)
}

/// Parses composer input into `(optional whisper target, message body)`.
/// Supports `/w <name> <text>` and `/w "<name>" <text>` with `\"` / `\\` escapes.
pub fn parse_composer(raw: &str) -> Result<(Option<String>, String), &'static str> {
    let trimmed = raw.trim_start();
    let Some((cmd, after_cmd)) = trimmed
        .split_once(char::is_whitespace)
        .or_else(|| (!trimmed.is_empty()).then_some((trimmed, "")))
        .filter(|(cmd, _)| matches!(*cmd, "/w" | "/whisper"))
    else {
        return Ok((None, sanitize_text(raw)));
    };
    let _ = cmd;
    let rest = after_cmd.trim_start();
    if rest.is_empty() {
        return Err("chat:whisper_syntax");
    }
    let (target, body) = if let Some(after_open) = rest.strip_prefix('"') {
        let mut target = String::new();
        let mut chars = after_open.char_indices();
        let mut closed_at = None;
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some((_, escaped @ ('"' | '\\'))) => target.push(escaped),
                    _ => return Err("chat:whisper_syntax"),
                },
                '"' => {
                    closed_at = Some(i + 1);
                    break;
                }
                _ => target.push(c),
            }
        }
        let Some(end) = closed_at else {
            return Err("chat:whisper_syntax");
        };
        let tail = &after_open[end..];
        let Some(body) = tail.strip_prefix(char::is_whitespace) else {
            return Err("chat:whisper_syntax");
        };
        (target, body)
    } else {
        let Some(split) = rest.find(char::is_whitespace) else {
            return Err("chat:whisper_syntax");
        };
        (rest[..split].to_owned(), &rest[split..])
    };
    if !valid_name(&target) {
        return Err("chat:invalid_target");
    }
    let text = validate_text(body)?;
    Ok((Some(target.trim().to_owned()), text))
}

pub fn truncate_bubble(text: &str) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(BUBBLE_MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub fn format_message(sender_name: &str, scope: &ChatScope, text: &str) -> String {
    match scope {
        ChatScope::Global => format!("[{sender_name}] {text}"),
        ChatScope::Whisper { to_name, .. } => format!("[{sender_name} → {to_name}] {text}"),
    }
}

#[derive(Clone, Debug)]
pub struct RateLimiter {
    tokens: f64,
    updated_at: f64,
    last_reject_at: f64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self {
            tokens: RATE_BURST,
            updated_at: 0.0,
            last_reject_at: -REJECT_COOLDOWN_SECS,
        }
    }
}

impl RateLimiter {
    /// Returns `Ok(())` if allowed, `Err(send_reject_reply)` if rate-limited.
    pub fn allow(&mut self, now: f64) -> Result<(), bool> {
        let elapsed = (now - self.updated_at).max(0.0);
        self.updated_at = self.updated_at.max(now);
        self.tokens = (self.tokens + elapsed / RATE_REFILL_SECS).min(RATE_BURST);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else if now - self.last_reject_at >= REJECT_COOLDOWN_SECS {
            self.last_reject_at = now;
            Err(true)
        } else {
            Err(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_and_validate_handle_linebreaks_controls_and_limit() {
        assert_eq!(validate_text(" \r\n\t\x07 "), Err("chat:empty"));
        assert_eq!(validate_text("hi\r\nthere\n!"), Ok("hi there !".into()));
        let ok = "你".repeat(MAX_CHARS);
        assert_eq!(validate_text(&ok).unwrap().chars().count(), MAX_CHARS);
        let over = "你".repeat(MAX_CHARS + 1);
        assert_eq!(validate_text(&over), Err("chat:too_long"));
    }

    #[test]
    fn whisper_parser_handles_spaces_escapes_and_rejects_malformed() {
        assert_eq!(parse_composer("hello world"), Ok((None, "hello world".into())));
        assert_eq!(
            parse_composer("/whisper Bob secret"),
            Ok((Some("Bob".into()), "secret".into()))
        );
        assert_eq!(
            parse_composer("/w Alice hi there"),
            Ok((Some("Alice".into()), "hi there".into()))
        );
        assert_eq!(
            parse_composer(r#"/w "Alice \"A\" \\ B" hello"#),
            Ok((Some(r#"Alice "A" \ B"#.into()), "hello".into()))
        );
        assert_eq!(parse_composer("/w"), Err("chat:whisper_syntax"));
        assert_eq!(parse_composer("/whisper"), Err("chat:whisper_syntax"));
        assert_eq!(parse_composer("/w Alice"), Err("chat:whisper_syntax"));
        assert_eq!(parse_composer(r#"/w "Alice"hi"#), Err("chat:whisper_syntax"));
        assert_eq!(parse_composer(r#"/w "Alice hi"#), Err("chat:whisper_syntax"));
        assert_eq!(parse_composer(r#"/w "A\x" hi"#), Err("chat:whisper_syntax"));
        assert_eq!(parse_composer(r#"/w "Alice"   "#), Err("chat:empty"));
    }

    #[test]
    fn rate_limiter_enforces_burst_refill_and_rejection_cooldown() {
        let mut limiter = RateLimiter::default();
        assert_eq!(limiter.allow(0.0), Ok(()));
        assert_eq!(limiter.allow(0.0), Ok(()));
        assert_eq!(limiter.allow(0.0), Ok(()));
        assert_eq!(limiter.allow(0.1), Err(true));
        assert_eq!(limiter.allow(0.2), Err(false));
        assert_eq!(limiter.allow(0.7), Err(true));
        assert_eq!(limiter.allow(1.5), Ok(()));
    }

    #[test]
    fn bubble_truncates_by_unicode_scalars() {
        let exact = "字".repeat(BUBBLE_MAX_CHARS);
        assert_eq!(truncate_bubble(&exact), exact);
        let longer = "字".repeat(BUBBLE_MAX_CHARS + 5);
        assert_eq!(truncate_bubble(&longer), format!("{exact}…"));
    }
}
