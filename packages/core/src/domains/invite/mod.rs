//! Links that let anyone who has them join a group.

mod model;
mod repository;
mod service;

pub use crate::domains::invite::model::{Invite, MAX_ACTIVE, TTL};
pub use crate::domains::invite::repository::InviteRepository;
pub use crate::domains::invite::service::{InviteService, IssuedInvite, Preview, is_live};
