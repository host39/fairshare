use uuid::Uuid;

/// A category every server has. `icon` is a Material Symbols name the apps draw.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BuiltIn {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub icon: &'static str,
}

const fn category(
    id: &'static str,
    name: &'static str,
    group: &'static str,
    icon: &'static str,
) -> BuiltIn {
    BuiltIn {
        id,
        name,
        group,
        icon,
    }
}

/// Used when an expense names none.
pub const DEFAULT_CATEGORY: &str = "general";
/// Marks settle-up payments.
pub const PAYMENT_CATEGORY: &str = "payment";

/// In display order. `spec/vectors.json` lists the same ones for the apps.
pub const BUILT_IN: &[BuiltIn] = &[
    category("food.dining", "Dining out", "Food and drink", "restaurant"),
    category(
        "food.groceries",
        "Groceries",
        "Food and drink",
        "local_grocery_store",
    ),
    category(
        "food.drinks",
        "Drinks and nightlife",
        "Food and drink",
        "local_bar",
    ),
    category("food.coffee", "Coffee", "Food and drink", "local_cafe"),
    category("home.rent", "Rent", "Home", "home"),
    category("home.utilities", "Utilities", "Home", "bolt"),
    category("home.internet", "Internet and phone", "Home", "wifi"),
    category(
        "home.supplies",
        "Household supplies",
        "Home",
        "cleaning_services",
    ),
    category("home.furniture", "Furniture", "Home", "chair"),
    category("home.maintenance", "Maintenance", "Home", "build"),
    category("home.pets", "Pets", "Home", "pets"),
    category(
        "transport.fuel",
        "Fuel",
        "Transportation",
        "local_gas_station",
    ),
    category(
        "transport.parking",
        "Parking",
        "Transportation",
        "local_parking",
    ),
    category(
        "transport.taxi",
        "Taxi and rideshare",
        "Transportation",
        "local_taxi",
    ),
    category(
        "transport.transit",
        "Public transit",
        "Transportation",
        "directions_bus",
    ),
    category("transport.car", "Car", "Transportation", "directions_car"),
    category("travel.flights", "Flights", "Travel", "flight"),
    category("travel.lodging", "Lodging", "Travel", "hotel"),
    category("travel.activities", "Activities", "Travel", "attractions"),
    category("entertainment.movies", "Movies", "Entertainment", "movie"),
    category(
        "entertainment.games",
        "Games",
        "Entertainment",
        "sports_esports",
    ),
    category(
        "entertainment.music",
        "Music",
        "Entertainment",
        "music_note",
    ),
    category(
        "entertainment.sports",
        "Sports",
        "Entertainment",
        "sports_soccer",
    ),
    category(
        "entertainment.subscriptions",
        "Subscriptions",
        "Entertainment",
        "subscriptions",
    ),
    category("life.clothing", "Clothing", "Life", "checkroom"),
    category("life.gifts", "Gifts", "Life", "redeem"),
    category("life.medical", "Medical", "Life", "medical_services"),
    category("life.education", "Education", "Life", "school"),
    category("life.childcare", "Childcare", "Life", "child_care"),
    category("life.insurance", "Insurance", "Life", "shield"),
    category("life.taxes", "Taxes", "Life", "account_balance"),
    category("shopping", "Shopping", "Other", "shopping_bag"),
    category(DEFAULT_CATEGORY, "General", "Other", "receipt_long"),
    category(PAYMENT_CATEGORY, "Payment", "Other", "payments"),
];

const CUSTOM_PREFIX: &str = "custom.";

pub fn built_in(id: &str) -> Option<&'static BuiltIn> {
    BUILT_IN.iter().find(|category| category.id == id)
}

/// The built-in categories an expense can have.
pub fn category_ids() -> Vec<&'static str> {
    BUILT_IN
        .iter()
        .map(|category| category.id)
        .filter(|id| *id != PAYMENT_CATEGORY)
        .collect()
}

/// The id of a category someone made.
pub fn custom_id(id: Uuid) -> String {
    format!("{CUSTOM_PREFIX}{id}")
}

/// Whether `id` has the form of a category someone made: `custom.` and a lowercase UUID.
pub fn is_custom(id: &str) -> bool {
    id.strip_prefix(CUSTOM_PREFIX)
        .is_some_and(|rest| Uuid::try_parse(rest).is_ok_and(|parsed| parsed.to_string() == rest))
}
