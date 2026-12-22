use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::assist::convert::Converter;
use crate::domains::assist::service::DraftRequest;
use crate::domains::expense::{Item, MAX_TOTAL, Method, Payer, SplitInput, parse_date};
use crate::domains::group::{DefaultSplit, Group, SplitMethod};
use crate::domains::person::Person;
use crate::domains::rates::RateTable;
use crate::domains::receipt::reconcile;
use crate::domains::receipt::scan::suggested;
use crate::ports::assistant::DraftExtract;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::Decimal;

/// Everyone and everything the provider may refer to.
#[derive(Clone, Debug)]
pub struct Known {
    pub me: Person,
    /// Without the person themselves.
    pub people: BTreeMap<Uuid, Person>,
    pub groups: BTreeMap<Uuid, Group>,
    pub friends: BTreeSet<Uuid>,
}

impl Known {
    /// The group the person picked, else the one of theirs the provider chose.
    fn group(&self, request: &DraftRequest, extract: &DraftExtract) -> Option<&Group> {
        let id = request
            .group
            .or_else(|| extract.group_id.trim().parse().ok())?;
        self.groups.get(&id)
    }

    /// The currency of the draft: the group's, or the person's own outside groups.
    pub fn currency(&self, request: &DraftRequest, extract: &DraftExtract) -> &'static str {
        self.group(request, extract)
            .map_or(self.me.default_currency, |group| group.default_currency)
    }
}

/// An expense to review.
#[derive(Clone, Debug)]
pub struct Draft {
    pub group: Option<Uuid>,
    pub receipt: Option<Uuid>,
    pub description: String,
    pub currency: &'static str,
    pub total: i64,
    pub date: Date,
    pub category: &'static str,
    pub method: Method,
    pub payers: Vec<Payer>,
    pub splits: Vec<SplitInput>,
    pub items: Vec<Item>,
    pub tax: i64,
    pub tip: i64,
    /// What could not be used, or was changed.
    pub warnings: Vec<String>,
}

impl Draft {
    /// Makes a valid draft of what the provider read, and drops what it made up. `rates` convert
    /// amounts in another currency, typically those of a receipt from abroad.
    pub fn new(
        known: &Known,
        request: &DraftRequest,
        extract: &DraftExtract,
        today: Date,
        rates: Option<&RateTable>,
    ) -> DomainResult<Self> {
        let group = known.group(request, extract);
        let currency = known.currency(request, extract);
        let converter = Converter::new(&extract.currency, currency, rates)?;
        let description = extract.description.trim();
        let mut draft = Self {
            group: group.map(|group| group.id),
            receipt: request.receipt,
            description: if description.is_empty() {
                "Expense".to_owned()
            } else {
                description.to_owned()
            },
            currency,
            total: 0,
            date: parse_date(&extract.date).unwrap_or(today),
            category: suggested(&extract.category),
            method: Method::Equal,
            payers: Vec::new(),
            splits: Vec::new(),
            items: Vec::new(),
            tax: 0,
            tip: 0,
            warnings: Vec::new(),
        };
        let mut roster = Roster {
            known,
            group,
            left_out: BTreeSet::new(),
        };
        let (participants, preset) = draft.participants(&mut roster, &extract.participant_ids);
        if !extract.items.is_empty() {
            draft.itemize(extract, &converter, &mut roster, &participants)?;
            if draft.items.is_empty() {
                draft.warnings.push(
                    if preset.is_some() {
                        "Could not read any items, so the group's default split is used."
                    } else {
                        "Could not read any items, so the total is split equally."
                    }
                    .to_owned(),
                );
            }
        }
        if draft.items.is_empty() {
            (draft.tax, draft.tip) = (0, 0);
            draft.total = converter.amount(&extract.amount)?;
            draft.share(&participants, preset, group);
        }
        if draft.total == 0 {
            draft.warnings.push("Could not find an amount.".to_owned());
        }
        let payer = extract.payer_id.trim().parse().ok();
        draft.payers = vec![Payer {
            person: payer.filter(|id| roster.allows(*id)).unwrap_or(known.me.id),
            amount: draft.total,
        }];
        for name in extract.unmatched.iter().map(|name| name.trim()) {
            if !name.is_empty() {
                draft
                    .warnings
                    .push(format!("Could not match “{name}” to anyone you know."));
            }
        }
        draft.warnings.extend(converter.note(&extract.amount));
        Ok(draft)
    }

    /// The people the words name. When they name nobody, everyone in the group takes part, with
    /// the group's default split as in the app, or the person alone outside groups.
    fn participants<'a>(
        &mut self,
        roster: &mut Roster<'a>,
        named: &[String],
    ) -> (Vec<Uuid>, Option<&'a DefaultSplit>) {
        let ids = roster.resolve(named, &mut self.warnings);
        match roster.group {
            _ if !ids.is_empty() => (ids, None),
            None => (vec![roster.known.me.id], None),
            Some(group) => (
                group.members.clone(),
                group
                    .effective_split()
                    .filter(|split| split.method != SplitMethod::Equal),
            ),
        }
    }

    /// Fills in the lines of a receipt. One without an amount is left out, and one that names
    /// nobody is for all participants.
    fn itemize(
        &mut self,
        extract: &DraftExtract,
        converter: &Converter<'_>,
        roster: &mut Roster<'_>,
        participants: &[Uuid],
    ) -> DomainResult<()> {
        let mut sum = 0;
        for item in &extract.items {
            let amount = converter.amount(&item.amount)?;
            if amount == 0 {
                continue;
            }
            // Every amount is within the limit, so stopping at it keeps the sum small.
            sum += amount;
            if sum > MAX_TOTAL {
                return Err(too_large());
            }
            let mut people = roster.resolve(&item.participant_ids, &mut self.warnings);
            if people.is_empty() {
                people = participants.to_vec();
            }
            let name = item.name.trim();
            self.items.push(Item {
                name: if name.is_empty() { "Item" } else { name }.to_owned(),
                amount,
                people,
            });
        }
        if self.items.is_empty() {
            return Ok(());
        }
        self.method = Method::Itemized;
        self.tax = converter.amount(&extract.tax)?;
        self.tip = converter.amount(&extract.tip)?;
        self.total = sum + self.tax + self.tip;
        if self.total > MAX_TOTAL {
            return Err(too_large());
        }
        let printed = converter.amount(&extract.amount)?;
        if printed > 0 && printed != self.total {
            self.reach(printed);
        }
        Ok(())
    }

    /// Fits the lines to the printed total, or says that they do not.
    fn reach(&mut self, total: i64) {
        let amounts: Vec<i64> = self.items.iter().map(|item| item.amount).collect();
        let Some((amounts, tax)) = reconcile(&amounts, self.tip, total) else {
            self.warnings
                .push("The receipt total did not match its lines; check the amounts.".to_owned());
            return;
        };
        for (item, amount) in self.items.iter_mut().zip(amounts) {
            item.amount = amount;
        }
        (self.tax, self.total) = (tax, total);
    }

    fn share(
        &mut self,
        participants: &[Uuid],
        preset: Option<&DefaultSplit>,
        group: Option<&Group>,
    ) {
        let (Some(preset), Some(group)) = (preset, group) else {
            let split = |person: &Uuid| SplitInput {
                person: *person,
                value: String::new(),
            };
            self.splits = participants.iter().map(split).collect();
            return;
        };
        self.method = match preset.method {
            SplitMethod::Equal => Method::Equal,
            SplitMethod::Percent => Method::Percent,
            SplitMethod::Shares => Method::Shares,
        };
        self.splits = group
            .members
            .iter()
            .filter_map(|person| {
                let value = preset.values.get(person)?;
                // Zero leaves someone out.
                let part = Decimal::parse(value).is_none_or(|value| value.scaled() != 0);
                part.then(|| SplitInput {
                    person: *person,
                    value: value.clone(),
                })
            })
            .collect();
    }
}

fn too_large() -> DomainError {
    DomainError::validation("These amounts are too large for one expense.")
}

/// Who may take part: the members of the group, or the person and their friends outside groups.
struct Roster<'a> {
    known: &'a Known,
    group: Option<&'a Group>,
    left_out: BTreeSet<Uuid>,
}

impl Roster<'_> {
    fn allows(&self, id: Uuid) -> bool {
        id == self.known.me.id
            || match self.group {
                Some(group) => group.has(id),
                None => self.known.friends.contains(&id),
            }
    }

    /// The ids that may take part, once each. Warns once about everyone who is not in the group.
    fn resolve(&mut self, ids: &[String], warnings: &mut Vec<String>) -> Vec<Uuid> {
        let mut people = Vec::new();
        for id in ids.iter().filter_map(|id| id.trim().parse::<Uuid>().ok()) {
            if self.allows(id) {
                if !people.contains(&id) {
                    people.push(id);
                }
            } else if self.left_out.insert(id)
                && let (Some(person), Some(group)) = (self.known.people.get(&id), self.group)
            {
                warnings.push(format!(
                    "{} is not in {}, so they were left out.",
                    person.name, group.name
                ));
            }
        }
        people
    }
}
