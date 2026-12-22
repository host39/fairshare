use async_trait::async_trait;
use uuid::Uuid;

/// A message about something that happened. Each channel is used only when its address is set.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notification {
    /// What it is about, for logs.
    pub kind: &'static str,
    /// The email address. `None` sends no email.
    pub email: Option<String>,
    /// Whose devices to push to. `None` sends no push.
    pub person: Option<Uuid>,
    /// The recipient's account. Nothing is sent while it is disabled or deleted.
    pub account: Option<Uuid>,
    /// The recipient's name.
    pub name: String,
    pub subject: String,
    pub lines: Vec<String>,
    pub link: String,
}

/// Delivers messages by email and push. Delivery failures are logged, never returned: what a
/// message is about has already happened.
#[async_trait]
pub trait Notifier: Send + Sync {
    async fn notify(&self, notifications: Vec<Notification>);
}
