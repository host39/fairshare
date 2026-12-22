//! Copies what someone recorded on a device, before they had an account, into their account: all
//! of it or nothing, without messages to anyone.
//!
//! Importing again is safe. Groups, expenses, categories and people known by name keep the ids
//! the device chose, and people with an email are found by it.

mod people;
mod service;

pub(crate) use crate::domains::import::service::add;
pub use crate::domains::import::service::{
    Bundle, ImportCategory, ImportExpense, ImportGroup, ImportPerson, ImportService, Imported,
    MAX_CATEGORIES, MAX_COMMENTS, MAX_EXPENSES, MAX_GROUPS, MAX_PEOPLE,
};
