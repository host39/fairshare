//! Tidying the text people type.

/// Trims `text` and turns every run of white space into one space.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many characters `text` has.
pub fn length(text: &str) -> usize {
    text.chars().count()
}

/// The first `limit` characters of `text`, ending in `…` when some were cut.
pub fn excerpt(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Whether `text` is a color such as `#00897B`.
pub fn is_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidies_text() {
        assert_eq!(squash("  Fay\r\n Evans\t"), "Fay Evans");
        assert_eq!(excerpt("naïve", 3), "naï…");
        assert_eq!(excerpt("naïve", 5), "naïve");
        assert!(is_color("#00897B"));
        assert!(!is_color("#00897") && !is_color("00897B7") && !is_color("#0089é"));
    }
}
