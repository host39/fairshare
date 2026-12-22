//! People who take part in expenses.
//!
//! A person is not an account: someone can be in a group before they ever sign in, and stays in
//! the ledger, by name, after their account is deleted. Accounts belong to RSAuth.

mod email;
mod model;
mod notifications;
mod repository;
mod service;

pub use crate::domains::person::email::{is_domain, normalize_email};
pub use crate::domains::person::model::{Person, PersonPatch, Status, normalize_name};
pub use crate::domains::person::notifications::{
    Kind, Notifications, NotificationsPatch, Switches, SwitchesPatch,
};
pub use crate::domains::person::repository::PersonRepository;
pub(crate) use crate::domains::person::service::find;
pub use crate::domains::person::service::{
    Account, MAX_INVITES, MAX_PLACEHOLDERS, PersonService, attach_email, enroll, ensure, index,
    named, placeholder, send_invite,
};
