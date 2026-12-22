use serde_json::json;

use crate::shared::text;

/// What one Web Push message can carry: a record of 4096 bytes without the header, tag and
/// padding delimiter of its encryption (RFC 8291, section 4).
pub const MAX_PAYLOAD: usize = 3993;
const MAX_TITLE: usize = 120;
const MAX_BODY: usize = 600;

/// What a device shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub title: String,
    pub body: String,
    pub url: String,
}

impl Message {
    /// The message as JSON, with long text cut so that it fits. Characters that JSON escapes take
    /// up to six bytes, so it may take a second cut, of the body first.
    pub fn payload(&self) -> Vec<u8> {
        let mut title = clip(&self.title, MAX_TITLE);
        let mut body = clip(&self.body, MAX_BODY);
        loop {
            let payload = json!({ "title": title, "body": body, "url": self.url }).to_string();
            let over = payload.len().saturating_sub(MAX_PAYLOAD);
            let part = if body.is_empty() {
                &mut title
            } else {
                &mut body
            };
            if over == 0 || part.is_empty() {
                return payload.into_bytes();
            }
            *part = clip(part, text::length(part).saturating_sub(over));
        }
    }
}

/// At most `limit` characters of `text`, the last one `…` when it was cut.
fn clip(text: &str, limit: usize) -> String {
    let text = text::squash(text);
    match limit {
        0 => String::new(),
        _ if text::length(&text) <= limit => text,
        _ => text::excerpt(&text, limit - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_fits() {
        for text in ["é", "\u{1}", "\"", "👩‍👩‍👧 "] {
            let message = Message {
                title: text.repeat(500),
                body: text.repeat(5000),
                url: "https://example.com/".to_owned(),
            };
            let payload = message.payload();
            assert!(payload.len() <= MAX_PAYLOAD, "{text}");
            assert!(serde_json::from_slice::<serde_json::Value>(&payload).is_ok());
        }
    }

    #[test]
    fn keeps_short_text() {
        assert_eq!(clip(" Ada  paid ", 10), "Ada paid");
        assert_eq!(clip("Ada paid you", 5), "Ada …");
        assert_eq!(clip("Ada", 0), "");
    }
}
