use std::str::FromStr;

use jiff::Timestamp;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::expense::recurrence::Recurrence;
use crate::domains::expense::split::Normalized;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Expense,
    /// Money one person gave another to settle up.
    Payment,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expense => "expense",
            Self::Payment => "payment",
        }
    }
}

impl FromStr for Kind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "expense" => Ok(Self::Expense),
            "payment" => Ok(Self::Payment),
            other => Err(other.to_owned()),
        }
    }
}

/// How the total is divided.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Method {
    #[default]
    Equal,
    Exact,
    Percent,
    Shares,
    Adjustment,
    Itemized,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Exact => "exact",
            Self::Percent => "percent",
            Self::Shares => "shares",
            Self::Adjustment => "adjustment",
            Self::Itemized => "itemized",
        }
    }
}

impl FromStr for Method {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "equal" => Ok(Self::Equal),
            "exact" => Ok(Self::Exact),
            "percent" => Ok(Self::Percent),
            "shares" => Ok(Self::Shares),
            "adjustment" => Ok(Self::Adjustment),
            "itemized" => Ok(Self::Itemized),
            other => Err(other.to_owned()),
        }
    }
}

/// One person's part. `value` keeps what they typed for the split, so the expense can be edited.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Share {
    pub person: Uuid,
    pub paid: i64,
    pub owed: i64,
    pub value: String,
}

impl Share {
    /// Paid minus owed: positive when the person gets money back.
    pub fn net(&self) -> i64 {
        self.paid - self.owed
    }
}

/// A line of an itemized expense, shared evenly by `people`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    pub name: String,
    pub amount: i64,
    pub people: Vec<Uuid>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expense {
    pub id: Uuid,
    pub group: Option<Uuid>,
    pub kind: Kind,
    pub description: String,
    pub category: String,
    pub currency: &'static str,
    pub total: i64,
    pub date: Date,
    pub notes: String,
    pub method: Method,
    /// In order of person id.
    pub shares: Vec<Share>,
    pub items: Vec<Item>,
    pub tax: i64,
    pub tip: i64,
    pub receipt: Option<Uuid>,
    pub recurrence: Recurrence,
    /// When a recurring expense repeats next.
    pub next_date: Option<Date>,
    /// The day of the month a series falls on, so it returns to the 31st after 28 February.
    pub anchor_day: Option<i8>,
    pub created_by: Uuid,
    pub updated_by: Uuid,
    pub created_at: Timestamp,
    /// Also the version an edit is checked against.
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    /// How many comments it has. Lists and single reads fill it.
    pub comments: u32,
}

impl Expense {
    pub fn new(
        id: Uuid,
        kind: Kind,
        group: Option<Uuid>,
        actor: Uuid,
        content: Normalized,
        now: Timestamp,
    ) -> Self {
        let mut expense = Self {
            id,
            group,
            kind,
            description: String::new(),
            category: String::new(),
            currency: content.currency,
            total: 0,
            date: content.date,
            notes: String::new(),
            method: content.method,
            shares: Vec::new(),
            items: Vec::new(),
            tax: 0,
            tip: 0,
            receipt: None,
            recurrence: Recurrence::None,
            next_date: None,
            anchor_day: None,
            created_by: actor,
            updated_by: actor,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            comments: 0,
        };
        expense.replace(content, actor, now);
        expense
    }

    pub fn replace(&mut self, content: Normalized, actor: Uuid, now: Timestamp) {
        // Editing the copy booked on 28 February keeps the series on the 31st, unless its date
        // changes.
        let kept = self.anchor_day.filter(|_| content.date == self.date);
        self.anchor_day = (content.recurrence != Recurrence::None)
            .then(|| kept.unwrap_or_else(|| content.date.day()));
        self.next_date = self
            .anchor_day
            .map(|anchor| content.recurrence.next(content.date, anchor));
        self.description = content.description;
        self.category = content.category;
        self.currency = content.currency;
        self.total = content.total;
        self.date = content.date;
        self.notes = content.notes;
        self.method = content.method;
        self.shares = content.shares;
        self.items = content.items;
        self.tax = content.tax;
        self.tip = content.tip;
        self.receipt = content.receipt;
        self.recurrence = content.recurrence;
        self.updated_by = actor;
        self.updated_at = now;
    }

    /// Whether saving `content` would change nothing.
    pub fn matches(&self, content: &Normalized) -> bool {
        self.description == content.description
            && self.category == content.category
            && self.currency == content.currency
            && self.total == content.total
            && self.date == content.date
            && self.notes == content.notes
            && self.method == content.method
            && self.shares == content.shares
            && self.items == content.items
            && self.tax == content.tax
            && self.tip == content.tip
            && self.receipt == content.receipt
            && self.recurrence == content.recurrence
    }

    pub fn people(&self) -> Vec<Uuid> {
        self.shares.iter().map(|share| share.person).collect()
    }

    pub fn involves(&self, person: Uuid) -> bool {
        self.shares.iter().any(|share| share.person == person)
    }

    pub fn net(&self, person: Uuid) -> i64 {
        self.shares
            .iter()
            .find(|share| share.person == person)
            .map_or(0, Share::net)
    }
}
