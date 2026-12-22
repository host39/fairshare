use std::collections::BTreeMap;
use std::str::FromStr;

use uuid::Uuid;

use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::Decimal;

const FIELD: &str = "defaultSplit";

/// How a default split divides an expense. Only methods that do not depend on the total qualify.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SplitMethod {
    Equal,
    Percent,
    Shares,
}

impl SplitMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Percent => "percent",
            Self::Shares => "shares",
        }
    }
}

impl FromStr for SplitMethod {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "equal" => Ok(Self::Equal),
            "percent" => Ok(Self::Percent),
            "shares" => Ok(Self::Shares),
            _ => Err(DomainError::invalid(
                FIELD,
                "A default split is equal, percent or shares.",
            )),
        }
    }
}

/// The split new expenses of a group start with. The apps apply it when someone adds an expense;
/// it never changes saved ones.
///
/// The rules, which `packages/ledger/lib/default_split.dart` mirrors and `spec/vectors.json`
/// checks in both:
///
/// - `equal` takes no values.
/// - `percent` and `shares` have a value for every current member and nobody else: a plain decimal
///   with at most four decimals, never negative. Zero leaves a member out. Percentages add up to
///   exactly 100, shares to more than zero.
/// - A `percent` or `shares` split applies only while its members are exactly the group's. When
///   someone joins or leaves it counts as absent until it is saved again, so an old default never
///   quietly makes a wrong split.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultSplit {
    pub method: SplitMethod,
    pub values: BTreeMap<Uuid, String>,
}

impl DefaultSplit {
    /// Checks the split against the group's members and trims its values.
    pub fn validated(self, members: &[Uuid]) -> DomainResult<Self> {
        let invalid = |message: &str| Err(DomainError::invalid(FIELD, message));
        if self.method == SplitMethod::Equal {
            return if self.values.is_empty() {
                Ok(self)
            } else {
                invalid("An equal default split takes no values.")
            };
        }
        let mut sum = 0;
        let mut values = BTreeMap::new();
        for (person, value) in self.values {
            if !members.contains(&person) {
                return invalid("Only current members can be part of the default split.");
            }
            let value = value.trim();
            let Some(weight) = Decimal::parse(value) else {
                return invalid("Use plain decimal numbers with at most four decimal places.");
            };
            if weight.scaled() < 0 {
                return invalid("Values cannot be negative.");
            }
            sum += weight.scaled();
            values.insert(person, value.to_owned());
        }
        if values.len() != members.len() {
            return invalid("Give every member a value (0 leaves them out).");
        }
        if self.method == SplitMethod::Percent && sum != Decimal::HUNDRED.scaled() {
            return invalid("Percentages must add up to 100.");
        }
        if sum == 0 {
            return invalid("At least one share must be above zero.");
        }
        Ok(Self {
            method: self.method,
            values,
        })
    }

    /// Whether the split still fits a group with these members.
    pub fn fits(&self, members: &[Uuid]) -> bool {
        self.method == SplitMethod::Equal
            || (self.values.len() == members.len()
                && members
                    .iter()
                    .all(|member| self.values.contains_key(member)))
    }
}
