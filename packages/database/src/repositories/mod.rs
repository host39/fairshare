//! The `sqlx` side of the core's repository traits. [`SqlxStore`] opens a transaction for each
//! use case, and [`SqlxSession`] implements every trait on it, one module per aggregate.

mod activities;
mod blobs;
mod categories;
mod comments;
mod encryption;
mod expenses;
mod friends;
mod groups;
mod invites;
mod ledger;
mod people;
mod push;
mod quotas;
mod rates;
mod receipts;
mod reminders;
mod row;
mod sealed;
mod session;
mod signup;
mod stats;
mod vapid;

pub use crate::repositories::blobs::SqlxBlobStore;
pub use crate::repositories::session::{SqlxSession, SqlxStore};
pub use crate::repositories::vapid::ensure_vapid_key;
