//! Groups and who belongs to them.

mod model;
mod repository;
mod service;
mod split;

pub use crate::domains::group::model::{Group, GroupPatch, Kind, MAX_JOINED, MAX_MEMBERS};
pub use crate::domains::group::repository::GroupRepository;
pub(crate) use crate::domains::group::service::reserve;
pub use crate::domains::group::service::{
    GroupService, GroupSheet, GroupView, Invitee, NewGroup, create, existing, join, member, view,
};
pub use crate::domains::group::split::{DefaultSplit, SplitMethod};
