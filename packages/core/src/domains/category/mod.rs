//! Categories people make for themselves, beside the built-in ones of `expense`.
//!
//! Deleting one hides it from its owner's list and never rewrites history: expenses keep its id,
//! apps show them as General, and statistics count them there.

mod model;
mod repository;
mod service;

pub use crate::domains::category::model::{Category, CategoryInput, ICONS, MAX_CATEGORIES};
pub use crate::domains::category::repository::CategoryRepository;
pub use crate::domains::category::service::{CategoryService, create, delete, names};
