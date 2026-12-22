use async_trait::async_trait;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::domains::activity::{self, Event};
use crate::domains::balance;
use crate::domains::person::{self, Kind, Person, Status};
use crate::ports::notifier::Notification;
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::{self, Balances};

/// How long a reminder blocks the next one to the same person about the same thing.
const WINDOW: SignedDuration = SignedDuration::from_hours(24);
/// How many reminders one person sends another per window about anything, so sharing many groups
/// does not multiply them.
const MAX_PER_PERSON: u32 = 3;

/// A nudge about one group, or about everything.
#[derive(Clone, Debug)]
pub struct Reminder {
    pub id: Uuid,
    pub from: Uuid,
    pub to: Uuid,
    pub group: Option<Uuid>,
    /// What `to` owes `from`.
    pub owed: Balances,
    pub emailed: bool,
    pub sent_at: Timestamp,
}

#[async_trait]
pub trait ReminderRepository {
    /// Saves the reminder, unless one between the same people about the same thing was sent after
    /// `since`.
    async fn claim_reminder(&mut self, reminder: &Reminder, since: Timestamp)
    -> DomainResult<bool>;
}

#[derive(Clone)]
pub struct ReminderService {
    runtime: Runtime,
}

impl ReminderService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    /// Reminds `to` of what they owe `actor`, in one group or altogether.
    pub async fn send(&self, actor: Uuid, to: Uuid, group: Option<Uuid>) -> DomainResult<Reminder> {
        if to == actor {
            return Err(DomainError::invalid(
                "userId",
                "You cannot remind yourself.",
            ));
        }
        let mut work = self.runtime.begin().await?;
        let group = match group {
            Some(id) => {
                let group = work.db.group(id).await?.filter(|group| group.has(actor));
                Some(group.ok_or_else(|| DomainError::invalid("groupId", "Group not found."))?)
            }
            None => None,
        };
        let connected = match &group {
            Some(group) => group.has(to),
            None => work.db.connected(actor, to).await?,
        };
        let mut friend = balance::sheet(&mut work, actor)
            .await?
            .friends
            .remove(&to)
            .unwrap_or_default();
        let balances = match &group {
            Some(group) => friend.groups.remove(&group.id).unwrap_or_default(),
            None => friend.total,
        };
        let owed = positive(&balances);
        if !connected && owed.is_settled() {
            // Says nothing about people the caller has no link with.
            return Err(DomainError::not_found("Person"));
        }
        let target = person::find(&mut work, to).await?;
        let sender = person::find(&mut work, actor).await?;
        let within = group
            .as_ref()
            .map_or_else(String::new, |group| format!(" in {}", group.name));
        if owed.is_settled() {
            return Err(DomainError::conflict(format!(
                "{} does not owe you anything{within} right now.",
                target.name
            )));
        }
        if target.email.is_none() {
            return Err(DomainError::conflict(format!(
                "{} has no email address yet, so they cannot receive reminders. Add their email first.",
                target.name
            )));
        }
        let link = work.link(&match &group {
            Some(group) => format!("/groups/{}", group.id),
            None => format!("/friends/{actor}"),
        });
        let notice = notice(&target, &sender, &within, &owed, link);
        let reminder = Reminder {
            id: Uuid::new_v4(),
            from: actor,
            to,
            group: group.as_ref().map(|group| group.id),
            owed,
            emailed: notice.as_ref().is_some_and(|notice| notice.email.is_some()),
            sent_at: work.now,
        };
        claim(&mut work, &reminder, &target, &within).await?;
        let mut event = Event::new(actor, activity::Kind::ReminderSent)
            .involving(&[to])
            .with("targetName", target.name.as_str())
            .with("targetId", to.to_string())
            .with("balances", list(&reminder.owed));
        if let Some(group) = &group {
            event = event.group(group.id).with("groupName", group.name.as_str());
        }
        activity::record(&mut work, event).await?;
        if let Some(notice) = notice {
            work.notify(notice);
        }
        work.commit().await?;
        Ok(reminder)
    }
}

fn positive(balances: &Balances) -> Balances {
    let mut positive = Balances::default();
    for (currency, amount) in balances.iter().filter(|(_, amount)| *amount > 0) {
        positive.add(currency, amount);
    }
    positive
}

fn list(balances: &Balances) -> Value {
    balances
        .iter()
        .map(|(currency, amount)| json!({ "currency": currency, "amount": amount }))
        .collect()
}

/// Saves the reminder within its limits.
async fn claim(
    work: &mut Work,
    reminder: &Reminder,
    target: &Person,
    within: &str,
) -> DomainResult<()> {
    let now = work.now;
    if !work.db.claim_reminder(reminder, now - WINDOW).await? {
        return Err(DomainError::rate_limited(format!(
            "You already reminded {}{within} in the last 24 hours. Try again tomorrow.",
            target.name
        )));
    }
    let key = format!("remind:{}:{}", reminder.from, reminder.to);
    if !work.db.take(&key, MAX_PER_PERSON, WINDOW, now).await? {
        return Err(DomainError::rate_limited(format!(
            "You already sent {} {MAX_PER_PERSON} reminders in the last 24 hours. Try again tomorrow.",
            target.name
        )));
    }
    Ok(())
}

/// The message. Someone who was invited and never signed in has no devices, and gets the email.
fn notice(
    target: &Person,
    sender: &Person,
    within: &str,
    owed: &Balances,
    link: String,
) -> Option<Notification> {
    let sender = &sender.name;
    let subject = format!("{sender} sent you a reminder to settle up");
    let lines = vec![
        format!("{sender} sent you a friendly reminder to settle up{within}."),
        format!("You owe {sender} {}.", amounts(owed)),
        "Once you have paid them back, record the payment so your balances stay right.".to_owned(),
    ];
    if target.status() == Status::Invited {
        return target
            .notifications
            .email
            .on(Kind::Reminder)
            .then(|| Notification {
                kind: Kind::Reminder.as_str(),
                email: target.email.clone(),
                person: None,
                account: None,
                name: target.name.clone(),
                subject,
                lines,
                link,
            });
    }
    target.notice(Kind::Reminder, subject, lines, link)
}

/// Amounts as people say them: `$5.00, €12.50 and £3.00`.
fn amounts(balances: &Balances) -> String {
    let parts: Vec<String> = balances
        .iter()
        .map(|(currency, amount)| money::format(amount, currency))
        .collect();
    match parts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_only_what_is_owed() {
        let mut balances = Balances::default();
        balances.add("USD", 500);
        balances.add("EUR", 1250);
        balances.add("GBP", -300);
        assert_eq!(amounts(&positive(&balances)), "€12.50 and $5.00");
        balances.add("INR", 100);
        assert_eq!(amounts(&positive(&balances)), "€12.50, ₹1.00 and $5.00");
    }
}
