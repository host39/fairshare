//! Turns what someone wrote, with or without a photo of a receipt, into a draft of an expense.
//!
//! The AI provider only reads. Everything it answers is checked here, and nothing is saved: the
//! person reviews the draft.

mod convert;
mod draft;
mod service;

pub use crate::domains::assist::draft::Draft;
pub use crate::domains::assist::service::{AssistService, DraftRequest};
