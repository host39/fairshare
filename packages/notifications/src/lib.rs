//! Delivers what the domain wants to tell people: a queue in front of email over SMTP and
//! Web Push. The same push messages reach browsers through their push services and Android phones
//! through UnifiedPush distributors, so no vendor SDK or account is needed.

mod encryption;
mod mail;
mod outbox;
mod push;
mod vapid;

pub use crate::mail::Mailer;
pub use crate::outbox::{Delivery, Inbox, Outbox, outbox};
pub use crate::push::WebPush;
pub use crate::vapid::{KeyError, VapidKey};
