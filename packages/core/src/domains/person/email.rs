use crate::shared::errors::{DomainError, DomainResult};

const MAX_LENGTH: usize = 254;
const MAX_LOCAL: usize = 64;

/// Trims, lowercases and checks an email address.
pub fn normalize_email(text: &str) -> DomainResult<String> {
    let email = text.trim().to_lowercase();
    if email.is_empty() {
        return Err(DomainError::invalid("email", "Email is required."));
    }
    if !is_email(&email) {
        return Err(DomainError::invalid(
            "email",
            "Enter a valid email address.",
        ));
    }
    Ok(email)
}

fn is_email(email: &str) -> bool {
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    let local_ok = (1..=MAX_LOCAL).contains(&local.len())
        && local.split('.').all(|part| !part.is_empty())
        && local
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte));
    email.len() <= MAX_LENGTH && local_ok && is_domain(domain)
}

/// Whether `domain` is a domain name such as `example.com`.
pub fn is_domain(domain: &str) -> bool {
    domain.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_addresses() {
        assert_eq!(
            normalize_email("  Ada+flat@Example.COM ").ok().as_deref(),
            Some("ada+flat@example.com")
        );
        assert!(normalize_email("ada@localhost").is_ok());
        for bad in [
            "",
            "ada",
            "@example.com",
            "ada@",
            "a b@example.com",
            "Ada <ada@example.com>",
            "ada@exam ple.com",
            "ada@-example.com",
            "ada..b@example.com",
            "ada@example.com\r\nBcc: x@example.com",
        ] {
            assert!(normalize_email(bad).is_err(), "{bad}");
        }
        assert!(normalize_email(&format!("{}@example.com", "a".repeat(65))).is_err());
    }
}
