use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::expense::{BUILT_IN, BuiltIn, custom_id, is_custom};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::text;

/// How many categories one person can keep.
pub const MAX_CATEGORIES: usize = 200;
const MAX_NAME: usize = 40;
const DEFAULT_ICON: &str = "label";
const DEFAULT_GROUP: &str = "Other";

/// The Material Symbols names a category may use. The apps map each to a glyph, so the list only
/// grows together with them.
pub const ICONS: &[&str] = &[
    "restaurant",
    "local_grocery_store",
    "local_bar",
    "local_cafe",
    "home",
    "bolt",
    "wifi",
    "cleaning_services",
    "chair",
    "build",
    "pets",
    "local_gas_station",
    "local_parking",
    "local_taxi",
    "directions_bus",
    "directions_car",
    "flight",
    "hotel",
    "attractions",
    "movie",
    "sports_esports",
    "music_note",
    "sports_soccer",
    "subscriptions",
    "checkroom",
    "redeem",
    "medical_services",
    "school",
    "child_care",
    "shield",
    "account_balance",
    "shopping_bag",
    "receipt_long",
    "label",
    "star",
    "favorite",
    "work",
    "fitness_center",
    "park",
    "celebration",
    "cake",
    "savings",
    "devices",
    "menu_book",
    "palette",
    "volunteer_activism",
    "local_laundry_service",
    "content_cut",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Category {
    pub id: String,
    /// `None` for a built-in one.
    pub owner: Option<Uuid>,
    pub name: String,
    pub icon: String,
    pub group: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

/// A new category, or changes to one. `None` keeps a value.
#[derive(Clone, Debug, Default)]
pub struct CategoryInput {
    /// `custom.<uuid>`, chosen by a device that was offline.
    pub id: Option<String>,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub group: Option<String>,
}

impl From<&BuiltIn> for Category {
    fn from(category: &BuiltIn) -> Self {
        Self {
            id: category.id.to_owned(),
            owner: None,
            name: category.name.to_owned(),
            icon: category.icon.to_owned(),
            group: category.group.to_owned(),
            created_at: Timestamp::UNIX_EPOCH,
            updated_at: Timestamp::UNIX_EPOCH,
            deleted_at: None,
        }
    }
}

impl Category {
    pub fn new(owner: Uuid, mut input: CategoryInput, now: Timestamp) -> DomainResult<Self> {
        let id = match input.id.as_deref().map(str::trim) {
            None | Some("") => custom_id(Uuid::new_v4()),
            Some(id) => id.to_lowercase(),
        };
        if !is_custom(&id) {
            return Err(DomainError::invalid(
                "id",
                "Custom category ids look like custom.<uuid>.",
            ));
        }
        let mut category = Self {
            id,
            owner: Some(owner),
            name: String::new(),
            icon: DEFAULT_ICON.to_owned(),
            group: DEFAULT_GROUP.to_owned(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };
        input.name.get_or_insert_default();
        category.apply(input, now)?;
        Ok(category)
    }

    pub fn apply(&mut self, input: CategoryInput, now: Timestamp) -> DomainResult<()> {
        if let Some(name) = input.name {
            let name = text::squash(&name);
            if name.is_empty() {
                return Err(DomainError::invalid("name", "Give the category a name."));
            }
            if text::length(&name) > MAX_NAME {
                return Err(DomainError::invalid(
                    "name",
                    "Category names are limited to 40 characters.",
                ));
            }
            self.name = name;
        }
        if let Some(icon) = input.icon {
            let icon = or(icon.trim(), DEFAULT_ICON);
            if !ICONS.contains(&icon) {
                return Err(DomainError::invalid(
                    "icon",
                    "Choose one of the offered icons.",
                ));
            }
            icon.clone_into(&mut self.icon);
        }
        if let Some(group) = input.group {
            let group = or(group.trim(), DEFAULT_GROUP);
            if BUILT_IN.iter().all(|category| category.group != group) {
                return Err(DomainError::invalid(
                    "group",
                    "Choose one of the category groups.",
                ));
            }
            group.clone_into(&mut self.group);
        }
        self.updated_at = now;
        Ok(())
    }
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(input: CategoryInput) -> DomainResult<Category> {
        Category::new(Uuid::nil(), input, Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn checks_new_categories() -> DomainResult<()> {
        let named = |name: &str| CategoryInput {
            name: Some(name.to_owned()),
            ..CategoryInput::default()
        };
        let category = make(named("  Board   games "))?;
        assert_eq!(category.name, "Board games");
        assert_eq!(
            (category.icon.as_str(), category.group.as_str()),
            ("label", "Other")
        );
        assert!(is_custom(&category.id));
        for bad in [
            CategoryInput::default(),
            named(&"x".repeat(41)),
            CategoryInput {
                id: Some("general".to_owned()),
                ..named("Games")
            },
            CategoryInput {
                icon: Some("skull".to_owned()),
                ..named("Games")
            },
            CategoryInput {
                group: Some("Mine".to_owned()),
                ..named("Games")
            },
        ] {
            assert!(make(bad.clone()).is_err(), "{bad:?}");
        }
        Ok(())
    }

    #[test]
    fn offers_every_built_in_icon() {
        for category in BUILT_IN.iter().filter(|category| category.id != "payment") {
            assert!(ICONS.contains(&category.icon), "{}", category.icon);
        }
    }
}
