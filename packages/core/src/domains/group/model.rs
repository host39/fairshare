use std::str::FromStr;

use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::group::split::DefaultSplit;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;
use crate::shared::text;

/// How many people a group can have.
pub const MAX_MEMBERS: usize = 100;
/// How many groups one person can be in, archived ones included.
pub const MAX_JOINED: u32 = 1000;

const MAX_NAME: usize = 60;
const MAX_EMOJI: usize = 8;

/// What a group is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Home,
    Trip,
    Couple,
    Other,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Trip => "trip",
            Self::Couple => "couple",
            Self::Other => "other",
        }
    }
}

impl FromStr for Kind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "home" => Ok(Self::Home),
            "trip" => Ok(Self::Trip),
            "couple" => Ok(Self::Couple),
            "other" => Ok(Self::Other),
            _ => Err(DomainError::invalid("kind", "Unknown group type.")),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    pub kind: Kind,
    pub default_currency: &'static str,
    pub simplify_debts: bool,
    pub emoji: String,
    pub color: String,
    pub created_by: Uuid,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// As saved. [`Group::effective_split`] says whether it still applies.
    pub default_split: Option<DefaultSplit>,
    /// Who belongs to it now.
    pub members: Vec<Uuid>,
}

/// Changes to a group. `None` keeps a value.
#[derive(Clone, Debug, Default)]
pub struct GroupPatch {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub default_currency: Option<String>,
    pub simplify_debts: Option<bool>,
    pub emoji: Option<String>,
    pub color: Option<String>,
    pub archived: Option<bool>,
    /// `Some(None)` removes the default split.
    pub default_split: Option<Option<DefaultSplit>>,
}

impl Group {
    pub fn new(id: Uuid, created_by: Uuid, currency: &'static str, now: Timestamp) -> Self {
        Self {
            id,
            name: String::new(),
            kind: Kind::Other,
            default_currency: currency,
            simplify_debts: true,
            emoji: "👥".to_owned(),
            color: "#00897B".to_owned(),
            created_by,
            archived_at: None,
            created_at: now,
            updated_at: now,
            default_split: None,
            members: Vec::new(),
        }
    }

    pub fn apply(&mut self, patch: GroupPatch, now: Timestamp) -> DomainResult<()> {
        if let Some(name) = patch.name {
            self.rename(&name)?;
        }
        if let Some(kind) = patch.kind {
            self.kind = kind.parse()?;
        }
        if let Some(code) = patch.default_currency {
            self.default_currency = money::lookup(&code)
                .ok_or_else(|| DomainError::invalid("defaultCurrency", "Unsupported currency."))?
                .code;
        }
        self.simplify_debts = patch.simplify_debts.unwrap_or(self.simplify_debts);
        if let Some(emoji) = patch.emoji {
            let emoji = emoji.trim();
            if text::length(emoji) > MAX_EMOJI {
                return Err(DomainError::invalid("emoji", "Use a single emoji."));
            }
            self.emoji = emoji.to_owned();
        }
        if let Some(color) = patch.color {
            if !text::is_color(&color) {
                return Err(DomainError::invalid(
                    "color",
                    "Use a hex color such as #00897B.",
                ));
            }
            self.color = color.to_uppercase();
        }
        if let Some(split) = patch.default_split {
            self.default_split = split
                .map(|split| split.validated(&self.members))
                .transpose()?;
        }
        if let Some(archived) = patch.archived {
            self.archived_at = archived.then(|| self.archived_at.unwrap_or(now));
        }
        self.updated_at = now;
        Ok(())
    }

    fn rename(&mut self, name: &str) -> DomainResult<()> {
        let name = text::squash(name);
        if name.is_empty() {
            return Err(DomainError::invalid("name", "Give the group a name."));
        }
        if text::length(&name) > MAX_NAME {
            return Err(DomainError::invalid(
                "name",
                "Group names are limited to 60 characters.",
            ));
        }
        self.name = name;
        Ok(())
    }

    pub fn has(&self, person: Uuid) -> bool {
        self.members.contains(&person)
    }

    /// The default split, while it fits the members.
    pub fn effective_split(&self) -> Option<&DefaultSplit> {
        self.default_split
            .as_ref()
            .filter(|split| split.fits(&self.members))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Group {
        Group::new(Uuid::nil(), Uuid::nil(), "EUR", Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn checks_a_patch() {
        let text = |value: &str| Some(value.to_owned());
        for (field, patch) in [
            (
                "name",
                GroupPatch {
                    name: text(" "),
                    ..GroupPatch::default()
                },
            ),
            (
                "name",
                GroupPatch {
                    name: text(&"x".repeat(61)),
                    ..GroupPatch::default()
                },
            ),
            (
                "kind",
                GroupPatch {
                    kind: text("work"),
                    ..GroupPatch::default()
                },
            ),
            (
                "defaultCurrency",
                GroupPatch {
                    default_currency: text("XXX"),
                    ..GroupPatch::default()
                },
            ),
            (
                "emoji",
                GroupPatch {
                    emoji: text("123456789"),
                    ..GroupPatch::default()
                },
            ),
            (
                "color",
                GroupPatch {
                    color: text("green"),
                    ..GroupPatch::default()
                },
            ),
        ] {
            let refused = flat().apply(patch, Timestamp::UNIX_EPOCH);
            assert!(
                matches!(&refused, Err(DomainError::Validation { field: Some(name), .. }) if name == field),
                "{field}: {refused:?}"
            );
        }
    }

    #[test]
    fn archives_once() -> DomainResult<()> {
        let mut group = flat();
        let archive = |archived| GroupPatch {
            archived: Some(archived),
            ..GroupPatch::default()
        };
        let later = Timestamp::UNIX_EPOCH + jiff::SignedDuration::from_hours(1);
        group.apply(archive(true), Timestamp::UNIX_EPOCH)?;
        group.apply(archive(true), later)?;
        assert_eq!(group.archived_at, Some(Timestamp::UNIX_EPOCH));
        group.apply(archive(false), later)?;
        assert_eq!(group.archived_at, None);
        Ok(())
    }
}
