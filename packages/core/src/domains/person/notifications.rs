/// Something a person can be told about.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    ExpenseAdded,
    ExpenseUpdated,
    PaymentReceived,
    AddedToGroup,
    Reminder,
    /// For administrators and managers, when people wait to join.
    Approval,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ExpenseAdded => "expense-added",
            Self::ExpenseUpdated => "expense-updated",
            Self::PaymentReceived => "payment-received",
            Self::AddedToGroup => "added-to-group",
            Self::Reminder => "reminder",
            Self::Approval => "approval",
        }
    }
}

/// What one channel delivers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Switches {
    pub expense_added: bool,
    pub expense_updated: bool,
    pub payment_received: bool,
    pub added_to_group: bool,
    pub reminders: bool,
    pub approvals: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Self {
            expense_added: true,
            expense_updated: true,
            payment_received: true,
            added_to_group: true,
            reminders: true,
            approvals: true,
        }
    }
}

impl Switches {
    pub fn on(self, kind: Kind) -> bool {
        match kind {
            Kind::ExpenseAdded => self.expense_added,
            Kind::ExpenseUpdated => self.expense_updated,
            Kind::PaymentReceived => self.payment_received,
            Kind::AddedToGroup => self.added_to_group,
            Kind::Reminder => self.reminders,
            Kind::Approval => self.approvals,
        }
    }

    fn apply(&mut self, patch: SwitchesPatch) {
        let pairs = [
            (&mut self.expense_added, patch.expense_added),
            (&mut self.expense_updated, patch.expense_updated),
            (&mut self.payment_received, patch.payment_received),
            (&mut self.added_to_group, patch.added_to_group),
            (&mut self.reminders, patch.reminders),
            (&mut self.approvals, patch.approvals),
        ];
        for (switch, value) in pairs {
            *switch = value.unwrap_or(*switch);
        }
    }
}

/// What a person wants to hear about, per channel. Everything is on at first.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Notifications {
    pub email: Switches,
    pub push: Switches,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SwitchesPatch {
    pub expense_added: Option<bool>,
    pub expense_updated: Option<bool>,
    pub payment_received: Option<bool>,
    pub added_to_group: Option<bool>,
    pub reminders: Option<bool>,
    pub approvals: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NotificationsPatch {
    pub email: SwitchesPatch,
    pub push: SwitchesPatch,
}

impl Notifications {
    pub fn apply(&mut self, patch: NotificationsPatch) {
        self.email.apply(patch.email);
        self.push.apply(patch.push);
    }
}
