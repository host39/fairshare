//! Friends: people someone added, and everyone they share a group with.

mod repository;
mod service;

pub use crate::domains::friend::repository::FriendRepository;
pub use crate::domains::friend::service::{Friend, FriendDetail, FriendService, GroupShare};
