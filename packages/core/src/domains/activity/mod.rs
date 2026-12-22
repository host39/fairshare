//! The feed of what happened in someone's groups and with their friends.

mod model;
mod repository;
mod service;

pub use crate::domains::activity::model::{Activity, Data, Event, Kind, describe};
pub use crate::domains::activity::repository::{ActivityFilter, ActivityRepository};
pub use crate::domains::activity::service::{ActivityService, record};
