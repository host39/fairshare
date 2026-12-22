use std::fmt;
use std::str::FromStr;

use jiff::Timestamp;
use serde_json::{Map, Value};
use uuid::Uuid;

/// Names and amounts as they were when it happened.
pub type Data = Map<String, Value>;

macro_rules! kinds {
    ($($name:ident = $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Kind { $($name),+ }

        impl Kind {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$name => $text),+ }
            }
        }

        impl FromStr for Kind {
            type Err = String;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value { $($text => Ok(Self::$name),)+ other => Err(other.to_owned()) }
            }
        }
    };
}

kinds! {
    ExpenseCreated = "expense.created",
    ExpenseUpdated = "expense.updated",
    ExpenseDeleted = "expense.deleted",
    ExpenseRestored = "expense.restored",
    ExpenseStopped = "expense.stopped",
    PaymentCreated = "payment.created",
    CommentCreated = "comment.created",
    GroupCreated = "group.created",
    GroupUpdated = "group.updated",
    GroupDeleted = "group.deleted",
    GroupMemberAdded = "group.member-added",
    GroupMemberRemoved = "group.member-removed",
    GroupMemberJoined = "group.member-joined",
    FriendAdded = "friend.added",
    ReminderSent = "reminder.sent",
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Something to put in the feed.
#[derive(Clone, Debug)]
pub struct Event {
    pub actor: Uuid,
    pub kind: Kind,
    pub group: Option<Uuid>,
    pub expense: Option<Uuid>,
    /// Who sees it, besides the actor.
    pub involved: Vec<Uuid>,
    pub data: Data,
}

impl Event {
    pub fn new(actor: Uuid, kind: Kind) -> Self {
        Self {
            actor,
            kind,
            group: None,
            expense: None,
            involved: Vec::new(),
            data: Data::new(),
        }
    }

    #[must_use]
    pub fn group(mut self, id: Uuid) -> Self {
        self.group = Some(id);
        self
    }

    #[must_use]
    pub fn involving(mut self, people: &[Uuid]) -> Self {
        self.involved.extend_from_slice(people);
        self
    }

    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.data.insert(key.to_owned(), value.into());
        self
    }
}

/// An entry of the feed.
#[derive(Clone, Debug)]
pub struct Activity {
    pub id: Uuid,
    pub event: Event,
    pub created_at: Timestamp,
}

/// One line about `event`. The apps write the same text for what happens on the device
/// (`spec/vectors.json`).
pub fn describe(event: &Event, actor: &str) -> String {
    let text = |key: &str| event.data.get(key).and_then(Value::as_str).unwrap_or("");
    let group = text("groupName");
    let within = if group.is_empty() {
        String::new()
    } else {
        format!(" in {group}")
    };
    let description = text("description");
    let target = text("targetName");
    match event.kind {
        Kind::ExpenseCreated => format!("{actor} added “{description}”{within}"),
        Kind::ExpenseUpdated => format!("{actor} updated “{description}”{within}"),
        Kind::ExpenseDeleted => format!("{actor} deleted “{description}”{within}"),
        Kind::ExpenseRestored => format!("{actor} restored “{description}”{within}"),
        Kind::ExpenseStopped if within.is_empty() => format!(
            "“{description}” stopped repeating because someone in it is no longer connected"
        ),
        Kind::ExpenseStopped => format!(
            "“{description}” stopped repeating{within} because someone in it left the group"
        ),
        Kind::PaymentCreated => format!(
            "{actor} recorded a payment from {} to {}{within}",
            text("fromName"),
            text("toName")
        ),
        Kind::CommentCreated => format!("{actor} commented on “{description}”"),
        Kind::GroupCreated => format!("{actor} created the group {group}"),
        Kind::GroupUpdated => format!("{actor} updated the group {group}"),
        Kind::GroupDeleted => format!("{actor} deleted the group {group}"),
        Kind::GroupMemberAdded => format!("{actor} added {target} to {group}"),
        // Names are neither unique nor stable, so ids decide who left on their own.
        Kind::GroupMemberRemoved if text("targetId") == event.actor.to_string() => {
            format!("{actor} left {group}")
        }
        Kind::GroupMemberRemoved => format!("{actor} removed {target} from {group}"),
        Kind::GroupMemberJoined => format!("{actor} joined {group} with an invite link"),
        Kind::FriendAdded => format!("{actor} added {target} as a friend"),
        Kind::ReminderSent => format!("{actor} reminded {target} to settle up{within}"),
    }
}
