use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use jiff::tz::TimeZone;
use uuid::Uuid;

use crate::domains::assist::draft::{Draft, Known};
use crate::domains::expense::category_ids;
use crate::domains::group;
use crate::domains::person;
use crate::domains::rates::RatesService;
use crate::domains::receipt::ReceiptService;
use crate::domains::receipt::service::ai_disabled;
use crate::ports::assistant::{Assistant, Candidate, DraftInput, GroupOption};
use crate::ports::store::Runtime;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;
use crate::shared::text;

const MAX_TEXT: usize = 1000;

#[derive(Clone, Debug, Default)]
pub struct DraftRequest {
    pub text: String,
    pub group: Option<Uuid>,
    pub receipt: Option<Uuid>,
}

#[derive(Clone)]
pub struct AssistService {
    runtime: Runtime,
    /// `None` when the host set up no AI provider.
    assistant: Option<Arc<dyn Assistant>>,
    receipts: ReceiptService,
    rates: RatesService,
}

impl AssistService {
    pub fn new(
        runtime: Runtime,
        assistant: Option<Arc<dyn Assistant>>,
        receipts: ReceiptService,
        rates: RatesService,
    ) -> Self {
        Self {
            runtime,
            assistant,
            receipts,
            rates,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.assistant.is_some()
    }

    pub async fn draft(&self, actor: Uuid, mut request: DraftRequest) -> DomainResult<Draft> {
        let assistant = self.assistant.as_ref().ok_or_else(ai_disabled)?;
        let words = request.text.trim();
        if text::length(words) > MAX_TEXT {
            return Err(DomainError::invalid(
                "text",
                "Keep instructions under 1000 characters.",
            ));
        }
        if words.is_empty() && request.receipt.is_none() {
            return Err(DomainError::invalid(
                "text",
                "Describe the expense or add a receipt.",
            ));
        }
        // The transaction ends here, before the provider takes its time.
        let known = self.gather(actor, request.group).await?;
        let mut input = input(&known, words, self.today(&known), request.group);
        if let Some(id) = request.receipt {
            let (receipt, image) = self.receipts.image(actor, id).await?;
            input.image = Some(image);
            // Only its uploader may put a receipt on an expense, so a draft read from someone
            // else's leaves it off and can be saved as it is.
            if receipt.uploaded_by != actor {
                request.receipt = None;
            }
        }
        let today = self.today(&known);
        let extract = assistant.draft_expense(input).await?;
        let read = money::lookup(&extract.currency).map(|currency| currency.code);
        let rates = match read {
            Some(code) if code != known.currency(&request, &extract) => self.rates.latest().await?,
            _ => None,
        };
        Draft::new(&known, &request, &extract, today, rates.as_ref())
    }

    /// The date where the person is.
    fn today(&self, known: &Known) -> jiff::civil::Date {
        let zone = TimeZone::get(&known.me.timezone).unwrap_or(TimeZone::UTC);
        self.runtime.now().to_zoned(zone).date()
    }

    /// Everyone and everything the provider may refer to: one group, or all of someone's groups
    /// and friends.
    async fn gather(&self, actor: Uuid, only: Option<Uuid>) -> DomainResult<Known> {
        let mut work = self.runtime.begin().await?;
        let me = person::find(&mut work, actor).await?;
        let (groups, friends) = match only {
            Some(id) => (
                vec![group::member(&mut work, actor, id).await?],
                BTreeSet::new(),
            ),
            None => (
                work.db.groups_of(actor, false).await?,
                work.db.connections(actor).await?.into_iter().collect(),
            ),
        };
        let mut ids: BTreeSet<Uuid> = friends.clone();
        ids.extend(groups.iter().flat_map(|group| group.members.iter()));
        ids.remove(&actor);
        let ids: Vec<Uuid> = ids.into_iter().collect();
        let people = person::index(&mut work, &ids).await?;
        Ok(Known {
            me,
            people: people.into_iter().collect(),
            groups: groups
                .into_iter()
                .map(|group| (group.id, group))
                .collect::<BTreeMap<_, _>>(),
            friends,
        })
    }
}

fn input(known: &Known, text: &str, today: jiff::civil::Date, group: Option<Uuid>) -> DraftInput {
    let chosen = group.and_then(|id| known.groups.get(&id));
    DraftInput {
        text: text.to_owned(),
        today: today.to_string(),
        currency: chosen.map_or(known.me.default_currency, |group| group.default_currency),
        me: Candidate {
            id: known.me.id,
            name: known.me.name.clone(),
        },
        people: known
            .people
            .values()
            .map(|person| Candidate {
                id: person.id,
                name: person.name.clone(),
            })
            .collect(),
        groups: known
            .groups
            .values()
            .map(|group| GroupOption {
                id: group.id,
                name: group.name.clone(),
                currency: group.default_currency,
                members: group.members.clone(),
            })
            .collect(),
        group,
        categories: category_ids(),
        image: None,
    }
}
