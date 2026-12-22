use std::collections::HashMap;

use uuid::Uuid;

use crate::domains::category::{self, CategoryInput};
use crate::domains::expense::{self, Comment, ExpenseInput, Kind, PAYMENT_CATEGORY, PaymentInput};
use crate::domains::group::{self, DefaultSplit, GroupPatch, NewGroup};
use crate::domains::import::people::Directory;
use crate::domains::person::{self, Person, normalize_email};
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};

pub const MAX_PEOPLE: usize = 1000;
pub const MAX_CATEGORIES: usize = category::MAX_CATEGORIES;
pub const MAX_GROUPS: usize = 500;
pub const MAX_EXPENSES: usize = 20_000;
pub const MAX_COMMENTS: usize = 50_000;
/// How many imports run at once. Each keeps a database connection, so more would starve every
/// other request.
const SLOTS: usize = 2;

/// Everything on the device. All people are named by the ids the device gave them.
#[derive(Clone, Debug, Default)]
pub struct Bundle {
    /// The device's owner.
    pub me: Uuid,
    pub people: Vec<ImportPerson>,
    pub categories: Vec<ImportCategory>,
    pub groups: Vec<ImportGroup>,
    pub expenses: Vec<ImportExpense>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportPerson {
    pub id: Uuid,
    pub name: String,
    pub email: String,
}

/// A category. Deleted ones come along, so the expenses in them keep theirs, and are deleted
/// again at the end.
#[derive(Clone, Debug, Default)]
pub struct ImportCategory {
    pub input: CategoryInput,
    pub is_deleted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ImportGroup {
    pub id: Uuid,
    pub patch: GroupPatch,
    pub members: Vec<Uuid>,
    /// People who left. They are members until the group's expenses are in.
    pub former: Vec<Uuid>,
}

#[derive(Clone, Debug)]
pub struct ImportExpense {
    pub kind: Kind,
    pub input: ExpenseInput,
}

#[derive(Clone, Debug, Default)]
pub struct Imported {
    /// Who each person on the device is now.
    pub people: HashMap<Uuid, Uuid>,
    pub categories: usize,
    pub groups: usize,
    pub expenses: usize,
}

#[derive(Clone)]
pub struct ImportService {
    runtime: Runtime,
}

impl ImportService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    pub async fn run(&self, actor: Uuid, bundle: Bundle) -> DomainResult<Imported> {
        let mut work = self.runtime.begin().await?;
        let result = add(&mut work, actor, bundle).await?;
        work.commit().await?;
        Ok(result)
    }
}

/// Adds everything in `bundle` to the account of `actor`.
pub(crate) async fn add(work: &mut Work, actor: Uuid, bundle: Bundle) -> DomainResult<Imported> {
    if bundle.people.len() > MAX_PEOPLE
        || bundle.categories.len() > MAX_CATEGORIES
        || bundle.groups.len() > MAX_GROUPS
        || bundle.expenses.len() > MAX_EXPENSES
        || bundle.comments.len() > MAX_COMMENTS
    {
        return Err(DomainError::validation(format!(
            "Import at most {MAX_PEOPLE} people, {MAX_CATEGORIES} categories, {MAX_GROUPS} groups, {MAX_EXPENSES} expenses and {MAX_COMMENTS} comments at a time."
        )));
    }
    work.quiet = true;
    claim(work, actor).await?;
    let me = person::find(work, actor).await?;
    let mut result = Imported {
        people: HashMap::new(),
        categories: bundle.categories.len(),
        groups: bundle.groups.len(),
        expenses: bundle.expenses.len(),
    };
    let people = add_people(work, &me, &bundle).await?;
    for (index, category) in bundle.categories.iter().enumerate() {
        category::create(work, actor, category.input.clone())
            .await
            .map_err(|error| label(error, category_path(index), category_name(category)))?;
    }
    let former = add_groups(work, actor, &people, bundle.groups).await?;
    for (index, item) in bundle.expenses.into_iter().enumerate() {
        let name = item.input.description.clone();
        add_expense(work, actor, &people, item)
            .await
            .map_err(|error| label(error, format!("expenses[{index}]"), &name))?;
    }
    for (index, mut comment) in bundle.comments.into_iter().enumerate() {
        let path = format!("comments[{index}]");
        comment.person = people.person(comment.person)?;
        expense::restore_comment(work, actor, comment)
            .await
            .map_err(|error| label(error, path, ""))?;
    }
    for (group, person) in former {
        work.db.remove_member(group, person, work.now).await?;
    }
    retire(work, actor, &bundle.categories).await?;
    result.people = people.into_ids();
    Ok(result)
}

/// Lets each person run one import, and the server a few, until the transaction ends.
async fn claim(work: &mut Work, actor: Uuid) -> DomainResult<()> {
    if !work.db.try_lock(&format!("import:user:{actor}")).await? {
        return Err(DomainError::conflict(
            "An import into your account is already running. Wait for it to finish, then try again.",
        ));
    }
    for slot in 0..SLOTS {
        if work.db.try_lock(&format!("import:slot:{slot}")).await? {
            return Ok(());
        }
    }
    Err(DomainError::rate_limited(
        "The server is busy with other imports. Try again in a minute.",
    ))
}

async fn add_people(work: &mut Work, me: &Person, bundle: &Bundle) -> DomainResult<Directory> {
    let mut people = Directory::default();
    people.add(bundle.me, me.id, &me.name);
    for (index, item) in bundle.people.iter().enumerate() {
        let id = add_person(work, me, item)
            .await
            .map_err(|error| label(error, format!("people[{index}]"), &item.name))?;
        people.add(item.id, id, &item.name);
    }
    Ok(people)
}

async fn add_person(work: &mut Work, me: &Person, item: &ImportPerson) -> DomainResult<Uuid> {
    let person = if item.email.trim().is_empty() {
        person::placeholder(work, Some(item.id), &item.name, me).await?
    } else {
        if Some(normalize_email(&item.email)?) == me.email {
            return Ok(me.id);
        }
        person::ensure(work, &item.email, &item.name, me).await?.0
    };
    work.db.add_friend(me.id, person.id).await?;
    Ok(person.id)
}

/// Answers who has to leave which group again at the end.
async fn add_groups(
    work: &mut Work,
    actor: Uuid,
    people: &Directory,
    groups: Vec<ImportGroup>,
) -> DomainResult<Vec<(Uuid, Uuid)>> {
    let mut leaving = Vec::new();
    if groups.is_empty() {
        return Ok(leaving);
    }
    let path = |index: usize| format!("groups[{index}]");
    let mut everyone = vec![actor];
    let mut inputs = Vec::with_capacity(groups.len());
    for (index, item) in groups.into_iter().enumerate() {
        let name = item.patch.name.clone().unwrap_or_default();
        let former = former(people, &item).map_err(|error| label(error, path(index), &name))?;
        let input = new_group(people, item).map_err(|error| label(error, path(index), &name))?;
        everyone.extend(input.people.iter().chain(&former));
        inputs.push((name, input, former));
    }
    group::reserve(work, everyone).await?;
    for (index, (name, input, former)) in inputs.into_iter().enumerate() {
        let group = group::create(work, actor, input)
            .await
            .map_err(|error| label(error, path(index), &name))?;
        for person in former.into_iter().filter(|person| !group.has(*person)) {
            work.db.add_member(group.id, person, work.now).await?;
            leaving.push((group.id, person));
        }
    }
    Ok(leaving)
}

fn former(people: &Directory, item: &ImportGroup) -> DomainResult<Vec<Uuid>> {
    if item.former.len() > MAX_PEOPLE {
        return Err(DomainError::validation(format!(
            "A group can name at most {MAX_PEOPLE} people who left."
        )));
    }
    people.everyone(&item.former)
}

/// Members who are one person here join once. Their parts of the default split cannot be merged,
/// so that is refused.
fn new_group(people: &Directory, item: ImportGroup) -> DomainResult<NewGroup> {
    let mut patch = item.patch;
    if let Some(Some(split)) = patch.default_split.take() {
        people.check_distinct("defaultSplit", split.values.keys().copied())?;
        let values = split
            .values
            .into_iter()
            .map(|(local, value)| Ok((people.person(local)?, value)))
            .collect::<DomainResult<_>>()?;
        patch.default_split = Some(Some(DefaultSplit {
            method: split.method,
            values,
        }));
    }
    Ok(NewGroup {
        id: Some(item.id),
        patch,
        members: Vec::new(),
        people: people.everyone(&item.members)?,
    })
}

async fn add_expense(
    work: &mut Work,
    actor: Uuid,
    people: &Directory,
    item: ImportExpense,
) -> DomainResult<()> {
    let mut input = item.input;
    people.check_distinct("payers", input.payers.iter().map(|payer| payer.person))?;
    people.check_distinct("splits", input.splits.iter().map(|split| split.person))?;
    for payer in &mut input.payers {
        payer.person = people.person(payer.person)?;
    }
    for split in &mut input.splits {
        split.person = people.person(split.person)?;
    }
    for line in &mut input.items {
        people.check_distinct("items", line.people.iter().copied())?;
        line.people = people.everyone(&line.people)?;
    }
    if item.kind == Kind::Expense {
        // Devices could file an ordinary expense under payments, which only payments use here.
        if input.category == PAYMENT_CATEGORY {
            input.category.clear();
        }
        return expense::create(work, actor, input).await.map(|_| ());
    }
    let ([payer], [split]) = (&input.payers[..], &input.splits[..]) else {
        return Err(DomainError::invalid(
            "splits",
            "A payment needs exactly one payer and one recipient.",
        ));
    };
    let payment = PaymentInput {
        id: input.id,
        group: input.group,
        from: payer.person,
        to: split.person,
        amount: input.total,
        currency: input.currency,
        date: input.date,
        notes: input.notes,
    };
    expense::record_payment(work, actor, payment)
        .await
        .map(|_| ())
}

/// Deletes the categories that were deleted on the device, now that their expenses are in.
async fn retire(work: &mut Work, actor: Uuid, categories: &[ImportCategory]) -> DomainResult<()> {
    for (index, category) in categories.iter().enumerate() {
        let Some(id) = category.input.id.as_deref().filter(|_| category.is_deleted) else {
            continue;
        };
        match category::delete(work, actor, id).await {
            Err(error) if !error.is_not_found() => {
                return Err(label(error, category_path(index), category_name(category)));
            }
            _ => {}
        }
    }
    Ok(())
}

fn category_path(index: usize) -> String {
    format!("categories[{index}]")
}

fn category_name(category: &ImportCategory) -> &str {
    category.input.name.as_deref().unwrap_or_default()
}

/// Says which item of the bundle an error is about, so the app can point at it.
fn label(error: DomainError, path: String, name: &str) -> DomainError {
    let message = if name.is_empty() {
        error.to_string()
    } else {
        format!("“{name}”: {error}")
    };
    match error {
        DomainError::Validation { field, .. } => {
            let field = field.map_or_else(|| path.clone(), |field| format!("{path}.{field}"));
            DomainError::invalid(field, message)
        }
        DomainError::EntityNotFound { .. } => DomainError::invalid(path, message),
        DomainError::Conflict { .. } => DomainError::conflict(message),
        DomainError::RateLimited { .. } => DomainError::rate_limited(message),
        other => other,
    }
}
