use std::sync::Arc;

use futures_util::future::join_all;
use uuid::Uuid;

use crate::domains::push::device::{Device, DeviceInput};
use crate::domains::push::message::Message;
use crate::domains::push::repository::{PushSender, Saved, SendError};
use crate::ports::notifier::Notification;
use crate::ports::store::Runtime;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// Every message goes to all devices of a person, so they can have only so many.
pub const MAX_DEVICES: usize = 25;
/// A device is removed after this many failures in a row, for example when the server got a new
/// key.
const MAX_FAILURES: u32 = 25;

/// What became of one message.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Report {
    pub sent: usize,
    pub failed: usize,
    pub removed: usize,
}

#[derive(Clone)]
pub struct PushService {
    runtime: Runtime,
    /// `None` when the host turned push off.
    sender: Option<Arc<dyn PushSender>>,
    /// Whether push services may be on a private network.
    allow_private: bool,
}

impl PushService {
    pub fn new(runtime: Runtime, sender: Option<Arc<dyn PushSender>>, allow_private: bool) -> Self {
        Self {
            runtime,
            sender,
            allow_private,
        }
    }

    /// The key devices subscribe with, when this server sends push messages.
    pub fn public_key(&self) -> Option<&str> {
        self.sender.as_deref().map(PushSender::public_key)
    }

    fn sender(&self) -> DomainResult<&dyn PushSender> {
        self.sender.as_deref().ok_or_else(|| {
            DomainError::conflict("Push notifications are not enabled on this server.")
        })
    }

    /// Adds a device, or refreshes one that is known, and says whether it is new. A known one
    /// moves to `person`, because a browser or phone belongs to whoever is signed in on it.
    pub async fn register(
        &self,
        person: Uuid,
        session: Uuid,
        input: &DeviceInput,
    ) -> DomainResult<(Device, bool)> {
        self.sender()?;
        let mut work = self.runtime.begin().await?;
        let device = Device::new(person, session, input, self.allow_private, work.now)?;
        let saved = match work.db.save_device(&device, MAX_DEVICES).await? {
            Saved::New(device) => (device, true),
            Saved::Known(device) => (device, false),
            Saved::Full => {
                return Err(DomainError::conflict(
                    "You have too many devices registered for push notifications. Remove one first.",
                ));
            }
            Saved::SignedOut => {
                return Err(DomainError::conflict("Sign in again to continue."));
            }
        };
        work.commit().await?;
        Ok(saved)
    }

    pub async fn list(
        &self,
        person: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Device>> {
        let devices = self.runtime.begin().await?.db.devices(person).await?;
        Ok(PaginatedResult::slice(devices, page))
    }

    pub async fn remove(&self, person: Uuid, id: Uuid) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        if !work.db.delete_device(person, id).await? {
            return Err(DomainError::not_found("Device"));
        }
        work.commit().await
    }

    /// Sends a test to every device of `person`, whatever they want to hear about.
    pub async fn test(&self, person: Uuid) -> DomainResult<Report> {
        let sender = self.sender()?;
        let devices = self.runtime.begin().await?.db.devices(person).await?;
        if devices.is_empty() {
            return Err(DomainError::conflict(
                "No devices are registered for push notifications yet.",
            ));
        }
        let message = Message {
            title: "Test notification".to_owned(),
            body: format!(
                "Push notifications from {} work on this device.",
                self.runtime.app_name
            ),
            url: self.runtime.base_url.to_string(),
        };
        self.deliver(sender, devices, &message).await
    }

    /// Sends `notification` to the devices it is meant for, if any.
    pub async fn notify(&self, notification: &Notification) -> DomainResult<Report> {
        let (Some(sender), Some(person)) = (self.sender.as_deref(), notification.person) else {
            return Ok(Report::default());
        };
        let devices = self.runtime.begin().await?.db.devices(person).await?;
        let message = Message {
            title: notification.subject.clone(),
            body: notification.lines.join(" "),
            url: notification.link.clone(),
        };
        self.deliver(sender, devices, &message).await
    }

    /// Sends to all devices at once, then keeps what happened: a device the push service forgot
    /// goes, and one that keeps failing goes in the end.
    async fn deliver(
        &self,
        sender: &dyn PushSender,
        devices: Vec<Device>,
        message: &Message,
    ) -> DomainResult<Report> {
        let mut report = Report::default();
        if devices.is_empty() {
            return Ok(report);
        }
        let payload = message.payload();
        let sent = join_all(devices.iter().map(|device| sender.send(device, &payload))).await;
        let mut work = self.runtime.begin().await?;
        for (device, result) in devices.iter().zip(sent) {
            match result {
                Ok(()) => {
                    report.sent += 1;
                    work.db.device_worked(device.id, work.now).await?;
                }
                Err(SendError::Gone) => {
                    report.removed += 1;
                    work.db.delete_device(device.person, device.id).await?;
                }
                Err(error) => {
                    report.failed += 1;
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        device = %device.id,
                        "push.send.failed"
                    );
                    if matches!(error, SendError::Failed(_))
                        && work.db.device_failed(device.id, MAX_FAILURES).await?
                    {
                        report.removed += 1;
                    }
                }
            }
        }
        work.commit().await?;
        Ok(report)
    }
}
