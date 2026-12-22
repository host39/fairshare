use fairshare_contracts::{DefaultSplit, GroupResponse, Split};
use fairshare_core::shared::money::Currency;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use crate::api::ToolError;
use crate::tools::amount::{decimal, minor};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, JsonSchema, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Equal,
    Exact,
    Percent,
    Shares,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Exact => "exact",
            Self::Percent => "percent",
            Self::Shares => "shares",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SplitValue {
    pub user_id: Uuid,
    /// For exact the amount, for percent the percentage, for shares the number of shares. Always
    /// a decimal string.
    pub value: String,
}

/// How the assistant wants an expense split.
#[derive(Debug, Default)]
pub struct Wanted {
    pub method: Option<Method>,
    pub participants: Vec<Uuid>,
    pub values: Vec<SplitValue>,
}

impl Wanted {
    /// The method and splits to send. The group's default split applies when the assistant gave
    /// none of its own, and outside a group the caller always takes part.
    pub fn resolve<'a>(
        self,
        me: Uuid,
        group: Option<&'a GroupResponse>,
        currency: &Currency,
    ) -> Result<(&'a str, Vec<Split>), ToolError> {
        let is_open =
            self.method.is_none() && self.participants.is_empty() && self.values.is_empty();
        if let Some(preset) = group.and_then(|group| group.default_split.as_ref())
            && is_open
            && preset.method != Method::Equal.as_str()
        {
            return Ok(from_preset(preset));
        }
        let method = self.method.unwrap_or_default();
        if method == Method::Equal {
            if !self.values.is_empty() {
                return Err(ToolError::Invalid(
                    "splitValues need the splitMethod exact, percent or shares.".to_owned(),
                ));
            }
            let mut people = self.participants;
            match group {
                Some(group) if people.is_empty() => {
                    people = group.members.iter().map(|member| member.id).collect();
                }
                Some(_) => {}
                None => people.insert(0, me),
            }
            let mut splits: Vec<Split> = Vec::with_capacity(people.len());
            for user_id in people {
                if splits.iter().all(|split| split.user_id != user_id) {
                    let value = None;
                    splits.push(Split { user_id, value });
                }
            }
            return Ok((method.as_str(), splits));
        }
        let splits = self.values.into_iter().map(|entry| {
            let value = if method == Method::Exact {
                minor(&entry.value, currency)?.to_string()
            } else {
                decimal(&entry.value)?;
                entry.value.trim().to_owned()
            };
            Ok(Split {
                user_id: entry.user_id,
                value: Some(value),
            })
        });
        Ok((method.as_str(), splits.collect::<Result<_, ToolError>>()?))
    }
}

/// A member at zero takes no part.
fn from_preset(preset: &DefaultSplit) -> (&str, Vec<Split>) {
    let takes_part = |value: &str| decimal(value).map_or(true, |value| value.scaled() != 0);
    let splits = preset
        .values
        .iter()
        .filter(|(_, value)| takes_part(value))
        .map(|(user_id, value)| Split {
            user_id: *user_id,
            value: Some(value.clone()),
        })
        .collect();
    (&preset.method, splits)
}
