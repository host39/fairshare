use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::push::device::Device;
use crate::shared::errors::{BoxError, DomainResult};

/// What became of a device that registered.
#[derive(Clone, Debug)]
pub enum Saved {
    New(Device),
    /// It was known already, and is as it was with its new details.
    Known(Device),
    /// The person has as many devices as they may.
    Full,
    /// The sign-in that registered it ended meanwhile.
    SignedOut,
}

#[async_trait]
pub trait PushRepository {
    /// Saves a device, or gives the one with the same endpoint its new owner, session and
    /// details. New keys also reset its failures. Holds the count until the transaction ends, so
    /// devices registered at the same time cannot pass `limit` together.
    async fn save_device(&mut self, device: &Device, limit: usize) -> DomainResult<Saved>;
    /// The devices of `person`, newest first.
    async fn devices(&mut self, person: Uuid) -> DomainResult<Vec<Device>>;
    /// `false` when `person` has no such device.
    async fn delete_device(&mut self, person: Uuid, id: Uuid) -> DomainResult<bool>;
    async fn device_worked(&mut self, id: Uuid, now: Timestamp) -> DomainResult<()>;
    /// Counts a failed delivery, and removes the device at `limit`. Says whether it did.
    async fn device_failed(&mut self, id: Uuid, limit: u32) -> DomainResult<bool>;
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    /// The push service no longer knows the device.
    #[error("the push service no longer knows this device")]
    Gone,
    /// The server's fault, not the device's.
    #[error("the message does not fit")]
    TooLarge,
    #[error("the push service did not take the message")]
    Failed(#[source] BoxError),
}

/// Encrypts and delivers messages (RFC 8291 and RFC 8292). It gives up on a slow push service
/// within seconds, because people choose which one their device uses.
#[async_trait]
pub trait PushSender: Send + Sync {
    async fn send(&self, device: &Device, payload: &[u8]) -> Result<(), SendError>;
    /// The key devices subscribe with, in base64url.
    fn public_key(&self) -> &str;
}
