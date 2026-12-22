use std::sync::Arc;

use jiff::SignedDuration;
use uuid::Uuid;

use crate::domains::invite;
use crate::domains::person::{self, Account, Kind, Person, normalize_name};
use crate::domains::signup::policy::{Mode, Policy, Settings};
use crate::domains::signup::request::{JoinRequest, Status};
use crate::ports::accounts::Accounts;
use crate::ports::notifier::Notification;
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::{PaginatedResult, PaginationOptions};

const MAX_WAITING: u64 = 500;
/// How long a request waits for a decision.
const WAITING_TTL: SignedDuration = SignedDuration::from_hours(30 * 24);
/// Staff hear about a request unless one from less than this ago waits already.
const ANNOUNCE_EVERY: SignedDuration = SignedDuration::from_hours(1);

/// What became of someone who wants to join.
#[derive(Clone, Debug)]
pub enum Admission {
    Joined(Box<Person>),
    Waiting,
    Declined,
}

/// Someone acting for the host.
#[derive(Clone, Copy, Debug)]
pub struct Staff {
    pub person: Uuid,
    pub is_administrator: bool,
    pub is_manager: bool,
}

impl Staff {
    fn administrator(self) -> DomainResult<Self> {
        if self.is_administrator {
            return Ok(self);
        }
        Err(DomainError::forbidden("Only administrators can do that."))
    }

    fn approver(self) -> DomainResult<Self> {
        if self.is_administrator || self.is_manager {
            return Ok(self);
        }
        Err(DomainError::forbidden(
            "Only administrators and managers can do that.",
        ))
    }
}

#[derive(Clone)]
pub struct SignupService {
    runtime: Runtime,
    accounts: Arc<dyn Accounts>,
    /// The host's rules, until an administrator saves their own.
    defaults: Policy,
}

impl SignupService {
    pub fn new(runtime: Runtime, accounts: Arc<dyn Accounts>, defaults: Policy) -> Self {
        Self {
            runtime,
            accounts,
            defaults,
        }
    }

    /// The person behind an account that is already in.
    pub async fn enroll(&self, account: &Account) -> DomainResult<Person> {
        let mut work = self.runtime.begin().await?;
        let person = person::enroll(&mut work, account).await?;
        // An administrator can let an account in without looking at its request.
        if let Some(mut request) = work.db.join_request_of(account.id).await?
            && request.status != Status::Approved
        {
            request.status = Status::Approved;
            work.db.update_join_request(&request).await?;
        }
        work.commit().await?;
        Ok(person)
    }

    /// Lets a waiting account in, puts it in the queue, or refuses it. `invite` is the token of a
    /// link to a group.
    pub async fn join(&self, account: &Account, invite: Option<&str>) -> DomainResult<Admission> {
        let mut work = self.runtime.begin().await?;
        let policy = self.settings_in(&mut work).await?.policy;
        let email = account.email.as_deref().unwrap_or_default();
        let request = work.db.join_request_of(account.id).await?;
        let admitted = match policy.mode {
            Mode::Open => true,
            Mode::Closed => false,
            Mode::Approval => policy.allows(email),
            Mode::Invite => {
                policy.allows(email)
                    || work.db.person_by_email(email).await?.is_some()
                    || match invite {
                        Some(token) => {
                            invite::is_live(&mut work, self.accounts.as_ref(), token).await?
                        }
                        None => false,
                    }
            }
        };
        if admitted {
            drop(work);
            self.accounts.approve(account.id).await?;
            let person = self.enroll(account).await?;
            return Ok(Admission::Joined(Box::new(person)));
        }
        match (request.map(|request| request.status), policy.mode) {
            (Some(Status::Declined), _) => Ok(Admission::Declined),
            (Some(_), Mode::Approval) => Ok(Admission::Waiting),
            (None, Mode::Approval) => {
                self.ask(work, account).await?;
                Ok(Admission::Waiting)
            }
            // The account goes, so its address can come back when someone adds it.
            _ => {
                drop(work);
                self.accounts.reject(account.id).await?;
                Err(DomainError::forbidden(
                    "This server does not take new people without an invitation. Ask someone who uses it to add your email address, then sign in again.",
                ))
            }
        }
    }

    /// Files a request and tells the staff.
    async fn ask(&self, mut work: Work, account: &Account) -> DomainResult<()> {
        let email = account
            .email
            .clone()
            .ok_or_else(|| DomainError::invalid("email", "Email is required."))?;
        let request = JoinRequest {
            id: Uuid::new_v4(),
            account: account.id,
            name: normalize_name(&account.name, Some(&email))?,
            email,
            status: Status::Pending,
            requested_at: work.now,
            decided: None,
        };
        let waiting = work.db.waiting_requests().await?;
        if waiting.count >= MAX_WAITING {
            return Err(DomainError::rate_limited(
                "Too many people are waiting to join right now. Try again in a few days.",
            ));
        }
        if !work.db.insert_join_request(&request).await? {
            return Ok(());
        }
        let announced = |latest| work.now.duration_since(latest) < ANNOUNCE_EVERY;
        if !waiting.latest.is_some_and(announced) {
            self.announce(&mut work, &request).await?;
        }
        work.commit().await
    }

    async fn announce(&self, work: &mut Work, request: &JoinRequest) -> DomainResult<()> {
        let everyone = work.db.accounts().await?;
        let staff: Vec<Uuid> = self.accounts.staff(&everyone).await?.into_iter().collect();
        let who = format!("{} ({})", request.name, request.email);
        let app = work.app_name().to_owned();
        for person in work.db.people_by_account(&staff).await? {
            let notice = person.notice(
                Kind::Approval,
                format!("{who} wants to join {app}"),
                vec![
                    format!("{who} asked to join {app}."),
                    "Approve or decline them in Account, Administration.".to_owned(),
                ],
                work.link("/account/admin"),
            );
            if let Some(notice) = notice {
                work.notify(notice);
            }
        }
        Ok(())
    }

    async fn settings_in(&self, work: &mut Work) -> DomainResult<Settings> {
        let saved = work.db.signup_settings().await?;
        Ok(saved.unwrap_or_else(|| Settings {
            policy: self.defaults.clone(),
            updated: None,
        }))
    }

    /// The rules in force, for the sign-in page.
    pub async fn policy(&self) -> DomainResult<Policy> {
        let mut work = self.runtime.begin().await?;
        Ok(self.settings_in(&mut work).await?.policy)
    }

    pub async fn settings(&self, actor: Staff) -> DomainResult<Settings> {
        actor.administrator()?;
        self.settings_in(&mut self.runtime.begin().await?).await
    }

    pub async fn change_settings(&self, actor: Staff, policy: Policy) -> DomainResult<Settings> {
        actor.administrator()?;
        let mut work = self.runtime.begin().await?;
        let settings = Settings {
            policy,
            updated: Some((work.now, actor.person)),
        };
        work.db.save_signup_settings(&settings).await?;
        work.commit().await?;
        Ok(settings)
    }

    pub async fn requests(
        &self,
        actor: Staff,
        status: Status,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<JoinRequest>> {
        actor.approver()?;
        let mut work = self.runtime.begin().await?;
        work.db.join_requests(status, page).await
    }

    /// Lets someone in and tells them. Declining first does not rule it out.
    pub async fn approve(&self, actor: Staff, id: Uuid) -> DomainResult<JoinRequest> {
        actor.approver()?;
        let mut work = self.runtime.begin().await?;
        let mut request = pending(&mut work, id).await?;
        if request.status == Status::Approved {
            return Ok(request);
        }
        if self.settings_in(&mut work).await?.policy.mode == Mode::Closed {
            return Err(DomainError::conflict(format!(
                "Sign-up is closed, so {} could not sign in yet. Choose another sign-up mode in Administration, then approve the request.",
                request.email
            )));
        }
        request.status = Status::Approved;
        request.decided = Some((work.now, actor.person));
        work.db.update_join_request(&request).await?;
        let app = work.app_name().to_owned();
        work.notify(Notification {
            kind: "approved",
            email: Some(request.email.clone()),
            person: None,
            account: None,
            name: request.name.clone(),
            subject: format!("You can now sign in to {app}"),
            lines: vec![
                format!("Your request to join {app} was approved."),
                "Sign in with this email address to start.".to_owned(),
            ],
            link: work.link(""),
        });
        // Before the request is saved: when saving fails the person is in, and the next approval
        // changes nothing for them.
        self.accounts.approve(request.account).await?;
        work.commit().await?;
        Ok(request)
    }

    /// Refuses someone who waits. They see it when they sign in again.
    pub async fn decline(&self, actor: Staff, id: Uuid) -> DomainResult<JoinRequest> {
        actor.approver()?;
        let mut work = self.runtime.begin().await?;
        let mut request = pending(&mut work, id).await?;
        if request.status == Status::Approved {
            return Err(DomainError::conflict(format!(
                "{} is in already. Disable the account instead.",
                request.email
            )));
        }
        request.status = Status::Declined;
        request.decided = Some((work.now, actor.person));
        work.db.update_join_request(&request).await?;
        work.commit().await?;
        Ok(request)
    }

    /// Forgets the requests nobody decided in time. Those people can ask again.
    pub async fn clean_up(&self) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        work.db.purge_join_requests(work.now - WAITING_TTL).await?;
        work.commit().await
    }
}

async fn pending(work: &mut Work, id: Uuid) -> DomainResult<JoinRequest> {
    work.db
        .lock_join_request(id)
        .await?
        .ok_or_else(|| DomainError::not_found("Request"))
}
