//! Ports: traits and types that adapters in other crates implement. Repository ports live with
//! their domain (`domains/<name>/repository.rs`); [`store`] joins them into one session.

pub mod accounts;
pub mod assistant;
pub mod blobs;
pub mod clock;
pub mod logger;
pub mod notifier;
pub mod store;
pub mod vaults;
