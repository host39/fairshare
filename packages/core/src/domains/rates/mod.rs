//! Exchange rates, only for reading an AI draft in another currency. Expenses, payments and
//! balances stay in the currency they were entered in, so a new rate never changes what anyone
//! owes.

mod service;
mod table;

pub use crate::domains::rates::service::{RateRepository, RateSource, RatesService};
pub use crate::domains::rates::table::{Rate, RateTable};
