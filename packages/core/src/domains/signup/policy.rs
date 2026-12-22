use std::str::FromStr;

use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::person::{is_domain, normalize_email};
use crate::shared::errors::{DomainError, DomainResult};

/// How many entries the allowed list can have.
pub const MAX_ALLOWED: usize = 500;

/// Who may create an account.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    /// Anyone.
    Open,
    /// People someone added by email, holders of a group invite link, and the allowed list.
    #[default]
    Invite,
    /// Anyone may ask. An administrator or manager decides, except about the allowed list.
    Approval,
    /// Nobody new.
    Closed,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Invite => "invite",
            Self::Approval => "approval",
            Self::Closed => "closed",
        }
    }
}

impl FromStr for Mode {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_lowercase().as_str() {
            "open" => Ok(Self::Open),
            "invite" => Ok(Self::Invite),
            "approval" => Ok(Self::Approval),
            "closed" => Ok(Self::Closed),
            _ => Err(DomainError::invalid(
                "mode",
                "Choose open, invite, approval or closed.",
            )),
        }
    }
}

/// The rules in force. `allowed` holds email addresses, and whole domains as `@example.com`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Policy {
    pub mode: Mode,
    pub allowed: Vec<String>,
}

/// The policy, and who chose it. The host's own has nobody.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Settings {
    pub policy: Policy,
    pub updated: Option<(Timestamp, Uuid)>,
}

impl Policy {
    /// Checks the mode and tidies the list: lower case, `example.com` as `@example.com`, and
    /// nothing twice.
    pub fn new<'a>(mode: Mode, allowed: impl IntoIterator<Item = &'a str>) -> DomainResult<Self> {
        let mut entries = Vec::new();
        for text in allowed {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let entry = entry(text).ok_or_else(|| {
                DomainError::invalid(
                    "allowed",
                    format!("“{text}” is not an email address or a domain like @example.com."),
                )
            })?;
            if !entries.contains(&entry) {
                entries.push(entry);
            }
            if entries.len() > MAX_ALLOWED {
                return Err(DomainError::invalid(
                    "allowed",
                    format!("The allowed list is limited to {MAX_ALLOWED} entries."),
                ));
            }
        }
        Ok(Self {
            mode,
            allowed: entries,
        })
    }

    /// Whether `email` is on the allowed list.
    pub fn allows(&self, email: &str) -> bool {
        let domain = email.rfind('@').map_or("", |at| &email[at..]);
        self.allowed
            .iter()
            .any(|entry| entry == email || entry == domain)
    }
}

fn entry(text: &str) -> Option<String> {
    let text = text.to_lowercase();
    if text.trim_start_matches('@').contains('@') {
        return normalize_email(&text).ok();
    }
    let domain = text.strip_prefix('@').unwrap_or(&text);
    let is_public = domain.contains('.') && (3..=253).contains(&domain.len());
    (is_public && is_domain(domain)).then(|| format!("@{domain}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidies_the_list() -> DomainResult<()> {
        let policy = Policy::new(
            Mode::Invite,
            [" Example.com", "@example.com", "", "Ada@Other.org"],
        )?;
        assert_eq!(policy.allowed, ["@example.com", "ada@other.org"]);
        assert!(policy.allows("fay@example.com") && policy.allows("ada@other.org"));
        assert!(!policy.allows("fay@sub.example.com") && !policy.allows("bob@other.org"));
        assert!(!policy.allows("fay@badexample.com") && !policy.allows(""));
        Ok(())
    }

    #[test]
    fn refuses_what_is_no_address() {
        for bad in [
            "com",
            "@com",
            "a b.com",
            "@@example.com",
            "x@",
            ".example.com",
            "example.com.",
        ] {
            assert!(Policy::new(Mode::Open, [bad]).is_err(), "{bad}");
        }
        let many: Vec<String> = (0..=MAX_ALLOWED).map(|n| format!("d{n}.com")).collect();
        assert!(Policy::new(Mode::Open, many.iter().map(String::as_str)).is_err());
        assert!("domain".parse::<Mode>().is_err());
    }
}
