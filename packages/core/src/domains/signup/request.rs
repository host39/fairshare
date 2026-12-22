use std::str::FromStr;

use jiff::Timestamp;
use uuid::Uuid;

use crate::shared::errors::DomainError;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Status {
    #[default]
    Pending,
    Approved,
    Declined,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Declined => "declined",
        }
    }
}

impl FromStr for Status {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "approved" => Ok(Self::Approved),
            "declined" => Ok(Self::Declined),
            _ => Err(DomainError::invalid(
                "status",
                "Use pending, approved or declined.",
            )),
        }
    }
}

/// Someone who proved their email address and asked to join. It goes with their account.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JoinRequest {
    pub id: Uuid,
    pub account: Uuid,
    pub email: String,
    pub name: String,
    pub status: Status,
    pub requested_at: Timestamp,
    /// When it was decided, and by whom.
    pub decided: Option<(Timestamp, Uuid)>,
}
