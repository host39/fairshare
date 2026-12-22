//! Moves an account to encrypted records and back.
//!
//! The device does the encrypting: it reads everything, saves it to its encrypted spaces
//! (`sealed`), and then asks for the switch, which deletes the readable copy. Turning encryption
//! off is an import that deletes the encrypted copy.

mod repository;
mod service;

pub use crate::domains::encryption::repository::EncryptionRepository;
pub use crate::domains::encryption::service::{EncryptionService, Readiness};
