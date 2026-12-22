//! The browsers and phones people registered for Web Push, and delivering to them.

mod address;
mod device;
mod message;
mod repository;
mod service;

pub use crate::domains::push::address::is_blocked;
pub use crate::domains::push::device::{Device, DeviceInput, Platform};
pub use crate::domains::push::message::{MAX_PAYLOAD, Message};
pub use crate::domains::push::repository::{PushRepository, PushSender, Saved, SendError};
pub use crate::domains::push::service::{MAX_DEVICES, PushService, Report};
