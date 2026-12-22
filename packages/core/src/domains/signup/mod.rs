//! Who may join this server. RSAuth proves who someone is and keeps a new account waiting. These
//! rules decide whether it gets in.

mod policy;
mod repository;
mod request;
mod service;

pub use crate::domains::signup::policy::{MAX_ALLOWED, Mode, Policy, Settings};
pub use crate::domains::signup::repository::{SignupRepository, Waiting};
pub use crate::domains::signup::request::{JoinRequest, Status};
pub use crate::domains::signup::service::{Admission, SignupService, Staff};
