use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use fairshare_core::domains::push::PushService;
use fairshare_core::ports::accounts::Accounts;
use fairshare_core::ports::notifier::{Notification, Notifier};
use futures_util::{Stream, StreamExt, stream};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use crate::mail::Mailer;

const QUEUE: usize = 256;
/// Pushes to several people at once, so one whose devices answer slowly does not hold up the
/// others.
const PUSHES_AT_ONCE: usize = 4;
/// Longest a message waits for its mail server or push services.
const MAIL_TIMEOUT: Duration = Duration::from_secs(30);
const PUSH_TIMEOUT: Duration = Duration::from_secs(15);

/// Takes notifications without making a request wait for their delivery.
pub struct Outbox {
    mails: mpsc::Sender<Notification>,
    pushes: mpsc::Sender<Notification>,
}

/// The other end of an [`Outbox`].
pub struct Inbox {
    mails: mpsc::Receiver<Notification>,
    pushes: mpsc::Receiver<Notification>,
}

/// The queue comes in two halves because the services that fill it exist before those that
/// empty it.
pub fn outbox() -> (Outbox, Inbox) {
    let (mails, mail_inbox) = mpsc::channel(QUEUE);
    let (pushes, push_inbox) = mpsc::channel(QUEUE);
    let inbox = Inbox {
        mails: mail_inbox,
        pushes: push_inbox,
    };
    (Outbox { mails, pushes }, inbox)
}

fn put(queue: &mpsc::Sender<Notification>, name: &str, notification: Notification) {
    let kind = notification.kind;
    if let Err(error) = queue.try_send(notification) {
        let full = matches!(error, mpsc::error::TrySendError::Full(_));
        tracing::warn!(queue = name, kind, full, "notifications.queue.dropped");
    }
}

#[async_trait]
impl Notifier for Outbox {
    async fn notify(&self, notifications: Vec<Notification>) {
        for notification in notifications {
            if notification.person.is_some() {
                put(&self.pushes, "push", notification.clone());
            }
            if notification.email.is_some() {
                put(&self.mails, "mail", notification);
            }
        }
    }
}

/// The running delivery.
pub struct Delivery {
    stop: watch::Sender<bool>,
    tasks: JoinSet<()>,
}

impl Inbox {
    /// Starts delivering. Without a `mailer`, emails are dropped.
    pub fn deliver(
        self,
        accounts: Arc<dyn Accounts>,
        mailer: Option<Mailer>,
        push: PushService,
    ) -> Delivery {
        let (stop, stopped) = watch::channel(false);
        let mut tasks = JoinSet::new();
        let gate = Arc::clone(&accounts);
        let mailer = Arc::new(mailer);
        tasks.spawn(until(self.mails, stopped.clone()).for_each(move |mail| {
            let (gate, mailer) = (Arc::clone(&gate), Arc::clone(&mailer));
            async move {
                if let Some(mailer) = mailer.as_ref()
                    && may_know(gate.as_ref(), &mail).await
                {
                    send_mail(mailer, &mail).await;
                }
            }
        }));
        tasks.spawn(until(self.pushes, stopped).for_each_concurrent(
            PUSHES_AT_ONCE,
            move |message| {
                let (gate, push) = (Arc::clone(&accounts), push.clone());
                async move {
                    if may_know(gate.as_ref(), &message).await {
                        send_push(&push, &message).await;
                    }
                }
            },
        ));
        Delivery { stop, tasks }
    }
}

impl Delivery {
    /// Delivers what is queued, for at most `limit`. What is sent to the outbox from now on is
    /// dropped.
    pub async fn finish(mut self, limit: Duration) {
        self.stop.send_replace(true);
        let drained = async { while self.tasks.join_next().await.is_some() {} };
        if tokio::time::timeout(limit, drained).await.is_err() {
            tracing::warn!("notifications.queue.drain.timeout");
        }
    }
}

/// The messages of `inbox`. After `stop`, those that are waiting, then the end.
fn until(
    inbox: mpsc::Receiver<Notification>,
    stop: watch::Receiver<bool>,
) -> impl Stream<Item = Notification> {
    stream::unfold((inbox, stop), |(mut inbox, mut stop)| async move {
        let stopped = async {
            // An error means that the delivery itself is gone.
            let _ = stop.wait_for(|stopped| *stopped).await;
        };
        let next = tokio::select! {
            next = inbox.recv() => Some(next),
            () = stopped => None,
        };
        let next = match next {
            Some(next) => next,
            None => {
                inbox.close();
                inbox.recv().await
            }
        };
        next.map(|message| (message, (inbox, stop)))
    })
}

/// Someone whose account is disabled, deleted or not yet approved hears nothing. When that cannot
/// be checked, neither does anyone else.
async fn may_know(accounts: &dyn Accounts, notification: &Notification) -> bool {
    let Some(account) = notification.account else {
        return true;
    };
    match accounts.active(&[account]).await {
        Ok(active) => active.contains(&account),
        Err(error) => {
            tracing::error!(
                error = &error as &dyn std::error::Error,
                kind = notification.kind,
                "notifications.account.unknown"
            );
            false
        }
    }
}

async fn send_mail(mailer: &Mailer, mail: &Notification) {
    let result = tokio::time::timeout(MAIL_TIMEOUT, mailer.send(mail)).await;
    let error = match result {
        Ok(Ok(())) => return,
        Ok(Err(error)) => error.to_string(),
        Err(elapsed) => elapsed.to_string(),
    };
    tracing::error!(error, kind = mail.kind, "notifications.mail.failed");
}

async fn send_push(push: &PushService, message: &Notification) {
    match tokio::time::timeout(PUSH_TIMEOUT, push.notify(message)).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::error!(
            error = &error as &dyn std::error::Error,
            kind = message.kind,
            "notifications.push.failed"
        ),
        Err(_) => tracing::error!(kind = message.kind, "notifications.push.timeout"),
    }
}
