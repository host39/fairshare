use std::collections::HashMap;

use jiff::SignedDuration;
use uuid::Uuid;

use crate::domains::person::email::normalize_email;
use crate::domains::person::model::{Person, PersonPatch, Status, normalize_name};
use crate::ports::notifier::Notification;
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};

/// Invitations go to addresses nobody has vouched for, so one person sends at most this many
/// a day.
pub const MAX_INVITES: u32 = 20;
const INVITE_WINDOW: SignedDuration = SignedDuration::from_hours(24);

/// How many people known only by name one person can add, as many as an import may bring.
pub const MAX_PLACEHOLDERS: u32 = 1000;

/// Profiles.
#[derive(Clone)]
pub struct PersonService {
    runtime: Runtime,
    /// Whether the host lets people show their Gravatar picture.
    gravatar: bool,
}

impl PersonService {
    pub fn new(runtime: Runtime, gravatar: bool) -> Self {
        Self { runtime, gravatar }
    }

    pub async fn get(&self, id: Uuid) -> DomainResult<Person> {
        find(&mut self.runtime.begin().await?, id).await
    }

    pub async fn index(&self, ids: &[Uuid]) -> DomainResult<HashMap<Uuid, Person>> {
        index(&mut self.runtime.begin().await?, ids).await
    }

    /// The picture to show for `person`, if the host allows pictures.
    pub fn picture(&self, person: &Person, size: u32) -> Option<String> {
        self.gravatar.then(|| person.picture(size)).flatten()
    }

    pub async fn update(&self, id: Uuid, patch: PersonPatch) -> DomainResult<Person> {
        if patch.gravatar == Some(true) && !self.gravatar {
            return Err(DomainError::invalid(
                "gravatar",
                "Gravatar pictures are turned off on this server.",
            ));
        }
        let mut work = self.runtime.begin().await?;
        let mut person = find(&mut work, id).await?;
        person.apply(patch, work.now)?;
        work.db.update_person(&person).await?;
        work.commit().await?;
        Ok(person)
    }

    /// The person who signs in with `account`, if they joined.
    pub async fn by_account(&self, account: Uuid) -> DomainResult<Option<Person>> {
        self.runtime
            .begin()
            .await?
            .db
            .person_by_account(account)
            .await
    }

    /// Keeps the person's email the one their account has. An address that someone else on this
    /// server holds is left alone.
    pub async fn follow_email(
        &self,
        mut person: Person,
        email: Option<&str>,
    ) -> DomainResult<Person> {
        let email = email.and_then(|email| normalize_email(email).ok());
        if email.is_none() || person.email == email {
            return Ok(person);
        }
        let mut work = self.runtime.begin().await?;
        if let Some(address) = &email
            && work.db.person_by_email(address).await?.is_some()
        {
            return Ok(person);
        }
        person.email = email;
        person.updated_at = work.now;
        work.db.update_person(&person).await?;
        work.commit().await?;
        Ok(person)
    }
}

pub(crate) async fn find(work: &mut Work, id: Uuid) -> DomainResult<Person> {
    work.db
        .person(id)
        .await?
        .ok_or_else(|| DomainError::not_found("Person"))
}

/// The people among `ids`, by id.
pub async fn index(work: &mut Work, ids: &[Uuid]) -> DomainResult<HashMap<Uuid, Person>> {
    let people = work.db.people(ids).await?;
    Ok(people
        .into_iter()
        .map(|person| (person.id, person))
        .collect())
}

/// The person with `email`, invited by `inviter` when there is none, and whether they are new.
/// Without an email it adds someone known only by name. Call [`send_invite`] for new people.
pub async fn ensure(
    work: &mut Work,
    email: &str,
    name: &str,
    inviter: &Person,
) -> DomainResult<(Person, bool)> {
    if email.trim().is_empty() {
        let person = placeholder(work, None, name, inviter).await?;
        return Ok((person, true));
    }
    let email = normalize_email(email)?;
    if let Some(person) = work.db.person_by_email(&email).await? {
        if person.is_encrypted {
            return Err(DomainError::business_rule(
                format!(
                    "{} keeps their expenses encrypted. You can share with them only in an encrypted group.",
                    person.name
                ),
                "ENCRYPTED_PERSON",
            ));
        }
        return Ok((person, false));
    }
    let name = normalize_name(name, Some(&email))?;
    let mut person = Person::new(Uuid::new_v4(), name, work.now);
    person.email = Some(email.clone());
    person.default_currency = inviter.default_currency;
    if !work.quiet {
        spend_invite(work, inviter.id).await?;
    }
    if work.db.insert_person(&person).await? {
        return Ok((person, true));
    }
    // Someone else added the address at the same moment.
    let person = work.db.person_by_email(&email).await?;
    Ok((person.ok_or_else(DomainError::taken)?, false))
}

async fn spend_invite(work: &mut Work, inviter: Uuid) -> DomainResult<()> {
    let key = format!("invite:{inviter}");
    let now = work.now;
    if work.db.take(&key, MAX_INVITES, INVITE_WINDOW, now).await? {
        return Ok(());
    }
    Err(DomainError::rate_limited(format!(
        "You can invite up to {MAX_INVITES} new people by email a day. Try again tomorrow, or add them by name for now."
    )))
}

/// Emails `person`, whom `inviter` has just added, unless they have no address.
pub fn send_invite(work: &mut Work, person: &Person, inviter: &Person) {
    if person.status() != Status::Invited {
        return;
    }
    let app = work.app_name().to_owned();
    work.notify(Notification {
        kind: "invite",
        email: person.email.clone(),
        person: None,
        account: None,
        name: person.name.clone(),
        subject: format!("{} invited you to {app}", inviter.name),
        lines: vec![
            format!(
                "{} uses {app} to share expenses and added you.",
                inviter.name
            ),
            "Sign in with this email address to see what you share.".to_owned(),
        ],
        link: work.link(""),
    });
}

/// Adds someone known only by name, or returns the one `creator` already added with this id.
pub async fn placeholder(
    work: &mut Work,
    id: Option<Uuid>,
    name: &str,
    creator: &Person,
) -> DomainResult<Person> {
    if let Some(id) = id
        && let Some(person) = work.db.person(id).await?
    {
        let mine = person.status() == Status::Placeholder && person.created_by == Some(creator.id);
        return if mine {
            Ok(person)
        } else {
            Err(DomainError::taken())
        };
    }
    let name = normalize_name(name, None)?;
    if work.db.placeholders(creator.id).await? >= MAX_PLACEHOLDERS {
        return Err(DomainError::conflict(format!(
            "You have added {MAX_PLACEHOLDERS} people by name, the most you can. Give some of them an email, or remove ones you no longer need."
        )));
    }
    let id = id.filter(|id| !id.is_nil()).unwrap_or_else(Uuid::new_v4);
    let mut person = Person::new(id, name, work.now);
    person.default_currency = creator.default_currency;
    person.created_by = Some(creator.id);
    if !work.db.insert_person(&person).await? {
        return Err(DomainError::taken());
    }
    Ok(person)
}

/// Gives someone `actor` added by name an email address, so they can sign in. Anyone else is not
/// found, like an id that does not exist.
pub async fn attach_email(
    work: &mut Work,
    actor: Uuid,
    id: Uuid,
    email: &str,
) -> DomainResult<Person> {
    let mut person = work
        .db
        .person(id)
        .await?
        .filter(|person| person.created_by == Some(actor))
        .ok_or_else(|| DomainError::not_found("Friend"))?;
    if person.status() != Status::Placeholder {
        return Err(DomainError::conflict(
            "Only people you added by name can be given an email.",
        ));
    }
    let email = normalize_email(email)?;
    if work.db.person_by_email(&email).await?.is_some() {
        return Err(DomainError::conflict(
            "That email already belongs to an account. What you recorded for this person cannot be moved to that account, so add the account by email as a separate friend.",
        ));
    }
    spend_invite(work, actor).await?;
    person.email = Some(email);
    person.updated_at = work.now;
    work.db.update_person(&person).await?;
    let inviter = find(work, actor).await?;
    send_invite(work, &person, &inviter);
    Ok(person)
}

/// The sign-in account behind a person.
#[derive(Clone, Debug)]
pub struct Account {
    pub id: Uuid,
    /// The address its owner proved to read.
    pub email: Option<String>,
    pub name: String,
}

/// The person who signs in with `account`: the one they are already, the one others added under
/// the same address, or someone new.
pub async fn enroll(work: &mut Work, account: &Account) -> DomainResult<Person> {
    if let Some(person) = work.db.person_by_account(account.id).await? {
        return Ok(person);
    }
    let email = account
        .email
        .as_deref()
        .and_then(|email| normalize_email(email).ok());
    let known = match &email {
        Some(email) => work.db.person_by_email(email).await?,
        None => None,
    };
    if let Some(mut person) = known.clone().filter(|person| person.account_id.is_none()) {
        person.account_id = Some(account.id);
        if let Ok(name) = normalize_name(&account.name, None) {
            person.name = name;
        }
        person.updated_at = work.now;
        work.db.update_person(&person).await?;
        return Ok(person);
    }
    let name = normalize_name(&account.name, email.as_deref())?;
    let mut person = Person::new(Uuid::new_v4(), name, work.now);
    person.account_id = Some(account.id);
    // An address that another account still holds here stays theirs.
    person.email = email.filter(|_| known.is_none());
    if work.db.insert_person(&person).await? {
        return Ok(person);
    }
    // Another request of the same account came first.
    let person = work.db.person_by_account(account.id).await?;
    person.ok_or_else(DomainError::taken)
}

/// The name of `id`, for messages.
pub fn named(people: &HashMap<Uuid, Person>, id: Uuid) -> &str {
    people.get(&id).map_or("Someone", |person| &person.name)
}
