//! Currencies and exact integer arithmetic. Every amount is an `i64` in minor units; floats never
//! touch money.

mod allocate;
mod balances;
mod currency;
mod decimal;
mod format;

pub use crate::shared::money::allocate::{allocate, even};
pub use crate::shared::money::balances::{Balance, Balances};
pub use crate::shared::money::currency::{CURRENCIES, Currency, lookup};
pub use crate::shared::money::decimal::{Decimal, minor_units, tidy};
pub use crate::shared::money::format::{format, plain};
