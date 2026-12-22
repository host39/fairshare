//! Records that only their people's devices can read.
//!
//! A space holds the encrypted records and files that share one key: everything of one account, or
//! of one group. The server keeps them, counts their changes so devices can follow, and checks who
//! may write and with which key. It cannot check what is in them.

mod files;
mod model;
mod people;
mod repository;
mod service;

pub use crate::domains::sealed::model::{
    Batch, File, Invitation, Issued, MAX_BATCH, MAX_FILE, MAX_SEALED, Member, Page, Record, Saved,
    Space, Write,
};
pub use crate::domains::sealed::repository::SealedRepository;
pub use crate::domains::sealed::service::SealedService;
