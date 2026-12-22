use jiff::Timestamp;
use jiff::tz::TimeZone;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domains::person::notifications::{Kind, Notifications, NotificationsPatch};
use crate::ports::notifier::Notification;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;
use crate::shared::text;

const MAX_NAME: usize = 80;
const PALETTE: [&str; 10] = [
    "#00897B", "#5E35B1", "#E53935", "#FB8C00", "#3949AB", "#43A047", "#D81B60", "#00ACC1",
    "#6D4C41", "#8E24AA",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    /// Has an account.
    Active,
    /// Was added by email and never signed in.
    Invited,
    /// Is known only by name.
    Placeholder,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Invited => "invited",
            Self::Placeholder => "placeholder",
        }
    }
}

/// Someone who can take part in expenses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Person {
    pub id: Uuid,
    /// The RSAuth account they sign in with.
    pub account_id: Option<Uuid>,
    pub email: Option<String>,
    pub name: String,
    pub default_currency: &'static str,
    pub avatar_color: String,
    /// Shows the picture gravatar.com has for the email instead of initials.
    pub gravatar: bool,
    /// Keeps expenses in encrypted spaces only.
    pub is_encrypted: bool,
    pub timezone: String,
    pub notifications: Notifications,
    /// Who added them by name.
    pub created_by: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Changes to a profile. `None` keeps a value.
#[derive(Clone, Debug, Default)]
pub struct PersonPatch {
    pub name: Option<String>,
    pub default_currency: Option<String>,
    pub timezone: Option<String>,
    pub avatar_color: Option<String>,
    pub gravatar: Option<bool>,
    pub notifications: Option<NotificationsPatch>,
}

/// Tidies and checks a display name. An empty one becomes the part of `email` before the `@`.
pub fn normalize_name(name: &str, email: Option<&str>) -> DomainResult<String> {
    let mut name = text::squash(name);
    if name.is_empty() {
        email
            .and_then(|email| email.split('@').next())
            .ok_or_else(|| DomainError::invalid("name", "Add a name."))?
            .clone_into(&mut name);
    }
    if text::length(&name) > MAX_NAME {
        return Err(DomainError::invalid(
            "name",
            "Name must be 80 characters or fewer.",
        ));
    }
    Ok(name)
}

impl Person {
    /// Someone new. `name` must be normalized.
    pub fn new(id: Uuid, name: String, now: Timestamp) -> Self {
        let color = PALETTE[usize::from(id.as_bytes()[0]) % PALETTE.len()];
        Self {
            id,
            account_id: None,
            email: None,
            name,
            default_currency: "USD",
            avatar_color: color.to_owned(),
            gravatar: false,
            is_encrypted: false,
            timezone: "UTC".to_owned(),
            notifications: Notifications::default(),
            created_by: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn status(&self) -> Status {
        match (self.account_id, &self.email) {
            (Some(_), _) => Status::Active,
            (None, Some(_)) => Status::Invited,
            (None, None) => Status::Placeholder,
        }
    }

    pub fn apply(&mut self, patch: PersonPatch, now: Timestamp) -> DomainResult<()> {
        if let Some(name) = patch.name {
            self.name = normalize_name(&name, self.email.as_deref())?;
        }
        if let Some(code) = patch.default_currency {
            self.default_currency = money::lookup(&code)
                .ok_or_else(|| DomainError::invalid("defaultCurrency", "Unsupported currency."))?
                .code;
        }
        if let Some(timezone) = patch.timezone {
            if TimeZone::get(&timezone).is_err() {
                return Err(DomainError::invalid("timezone", "Unknown time zone."));
            }
            self.timezone = timezone;
        }
        if let Some(color) = patch.avatar_color {
            if !text::is_color(&color) {
                return Err(DomainError::invalid(
                    "avatarColor",
                    "Use a hex color such as #00897B.",
                ));
            }
            self.avatar_color = color.to_uppercase();
        }
        if let Some(gravatar) = patch.gravatar {
            self.gravatar = gravatar;
        }
        if let Some(notifications) = patch.notifications {
            self.notifications.apply(notifications);
        }
        self.updated_at = now;
        Ok(())
    }

    /// The address of the person's Gravatar picture at `size` pixels, when they turned it on.
    /// `d=404` lets apps fall back to initials for someone without a picture.
    pub fn picture(&self, size: u32) -> Option<String> {
        let email = self.email.as_ref().filter(|_| self.gravatar)?;
        let hash = hex(&Sha256::digest(email.as_bytes()));
        Some(format!("https://gravatar.com/avatar/{hash}?s={size}&d=404"))
    }

    /// Addresses a message about `kind` on the channels the person wants. `None` when they get
    /// nothing: they never signed in, or turned `kind` off everywhere.
    pub fn notice(
        &self,
        kind: Kind,
        subject: String,
        lines: Vec<String>,
        link: String,
    ) -> Option<Notification> {
        self.account_id?;
        let email = self.email.clone();
        let notification = Notification {
            kind: kind.as_str(),
            email: email.filter(|_| self.notifications.email.on(kind)),
            person: self.notifications.push.on(kind).then_some(self.id),
            account: self.account_id,
            name: self.name.clone(),
            subject,
            lines,
            link,
        };
        (notification.email.is_some() || notification.person.is_some()).then_some(notification)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> Person {
        let mut ada = Person::new(Uuid::nil(), "Ada".to_owned(), Timestamp::UNIX_EPOCH);
        ada.email = Some("ada@example.com".to_owned());
        ada.account_id = Some(Uuid::nil());
        ada
    }

    #[test]
    fn names_people() {
        assert_eq!(
            normalize_name(" Ada  L ", None).ok().as_deref(),
            Some("Ada L")
        );
        assert_eq!(
            normalize_name("", Some("ada@example.com")).ok().as_deref(),
            Some("ada")
        );
        assert!(normalize_name(" ", None).is_err());
        assert!(normalize_name(&"é".repeat(81), None).is_err());
    }

    #[test]
    fn checks_a_patch() {
        let mut person = ada();
        for patch in [
            PersonPatch {
                default_currency: Some("XXX".to_owned()),
                ..PersonPatch::default()
            },
            PersonPatch {
                timezone: Some("Mars/Base".to_owned()),
                ..PersonPatch::default()
            },
            PersonPatch {
                timezone: Some(String::new()),
                ..PersonPatch::default()
            },
            PersonPatch {
                avatar_color: Some("red".to_owned()),
                ..PersonPatch::default()
            },
        ] {
            assert!(person.apply(patch, Timestamp::UNIX_EPOCH).is_err());
        }
        let patch = PersonPatch {
            timezone: Some("Europe/Berlin".to_owned()),
            avatar_color: Some("#00acc1".to_owned()),
            default_currency: Some("eur".to_owned()),
            ..PersonPatch::default()
        };
        assert!(person.apply(patch, Timestamp::UNIX_EPOCH).is_ok());
        assert_eq!(person.avatar_color, "#00ACC1");
        assert_eq!(person.default_currency, "EUR");
    }

    #[test]
    fn shows_a_picture_only_when_asked() {
        let mut person = ada();
        assert_eq!(person.picture(80), None);
        person.gravatar = true;
        let picture = person.picture(80).unwrap_or_default();
        assert!(
            picture.starts_with("https://gravatar.com/avatar/b5fc85e5"),
            "{picture}"
        );
        person.email = None;
        assert_eq!(person.picture(80), None);
    }

    #[test]
    fn writes_only_where_people_want_it() {
        let mut person = ada();
        let notice = |person: &Person| {
            person.notice(Kind::ExpenseAdded, String::new(), Vec::new(), String::new())
        };
        assert!(notice(&person).is_some_and(|sent| sent.email.is_some() && sent.person.is_some()));
        person.notifications.email.expense_added = false;
        assert!(notice(&person).is_some_and(|sent| sent.email.is_none() && sent.person.is_some()));
        person.notifications.push.expense_added = false;
        assert_eq!(notice(&person), None);
        person.notifications = Notifications::default();
        person.account_id = None;
        assert_eq!(notice(&person), None);
    }
}
