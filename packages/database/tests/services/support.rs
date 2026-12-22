use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use fairshare_core::domains::activity::{ActivityFilter, ActivityService, Kind as Happening};
use fairshare_core::domains::balance::BalanceService;
use fairshare_core::domains::category::CategoryService;
use fairshare_core::domains::expense::{
    Expense, ExpenseFilter, ExpenseInput, ExpenseService, Payer, PaymentInput, SplitInput,
};
use fairshare_core::domains::friend::FriendService;
use fairshare_core::domains::group::{GroupPatch, GroupService, GroupView, Invitee, NewGroup};
use fairshare_core::domains::import::ImportService;
use fairshare_core::domains::invite::InviteService;
use fairshare_core::domains::person::{Account, PersonService};
use fairshare_core::domains::reminder::ReminderService;
use fairshare_core::domains::signup::{Mode, Policy, SignupService};
use fairshare_core::domains::stats::StatsService;
use fairshare_core::ports::accounts::Accounts;
use fairshare_core::ports::clock::Clock;
use fairshare_core::ports::notifier::{Notification, Notifier};
use fairshare_core::{BoxError, DomainError, DomainResult, PaginationOptions, Runtime};
use fairshare_database::SqlxStore;
use fairshare_database::operations::migrate::prepare;
use jiff::{SignedDuration, Timestamp};
use sqlx::PgPool;
use uuid::Uuid;

pub type TestResult = Result<(), BoxError>;

/// Everything a page asks for.
pub const ALL: PaginationOptions = PaginationOptions {
    limit: None,
    offset: 0,
};

/// A clock tests set.
pub struct Hands(Mutex<Timestamp>);

impl Hands {
    pub fn advance(&self, by: SignedDuration) {
        *self.0.lock().expect("clock") += by;
    }
}

impl Clock for Hands {
    fn now(&self) -> Timestamp {
        *self.0.lock().expect("clock")
    }
}

/// Keeps messages instead of sending them.
#[derive(Default)]
pub struct Outbox(Mutex<Vec<Notification>>);

impl Outbox {
    pub fn take(&self) -> Vec<Notification> {
        std::mem::take(&mut self.0.lock().expect("outbox"))
    }

    /// The subjects sent to `name` since the last look.
    pub fn subjects(&self, name: &str) -> Vec<String> {
        let sent = self.take().into_iter();
        sent.filter(|message| message.name == name)
            .map(|message| message.subject)
            .collect()
    }
}

#[async_trait]
impl Notifier for Outbox {
    async fn notify(&self, notifications: Vec<Notification>) {
        self.0.lock().expect("outbox").extend(notifications);
    }
}

/// Accounts as the server's adapter answers for them.
struct Directory(PgPool);

fn broken(error: sqlx::Error) -> DomainError {
    DomainError::internal("test.accounts.failed", error)
}

#[async_trait]
impl Accounts for Directory {
    async fn active(&self, accounts: &[Uuid]) -> DomainResult<HashSet<Uuid>> {
        let active = sqlx::query_scalar(
            "SELECT id FROM auth.users
             WHERE id = ANY($1) AND disabled_at IS NULL AND pending_since IS NULL",
        );
        let active: Vec<Uuid> = active
            .bind(accounts)
            .fetch_all(&self.0)
            .await
            .map_err(broken)?;
        Ok(active.into_iter().collect())
    }

    async fn approve(&self, account: Uuid) -> DomainResult<()> {
        sqlx::query("UPDATE auth.users SET pending_since = NULL WHERE id = $1")
            .bind(account)
            .execute(&self.0)
            .await
            .map_err(broken)?;
        Ok(())
    }

    async fn reject(&self, account: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM auth.users WHERE id = $1 AND pending_since IS NOT NULL")
            .bind(account)
            .execute(&self.0)
            .await
            .map_err(broken)?;
        Ok(())
    }

    async fn staff(&self, accounts: &[Uuid]) -> DomainResult<HashSet<Uuid>> {
        let staff: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM auth.users WHERE id = ANY($1) AND role <> 'user'")
                .bind(accounts)
                .fetch_all(&self.0)
                .await
                .map_err(broken)?;
        let active = self.active(accounts).await?;
        Ok(staff.into_iter().filter(|id| active.contains(id)).collect())
    }
}

/// A server without HTTP.
pub struct World {
    pub pool: PgPool,
    pub clock: Arc<Hands>,
    pub outbox: Arc<Outbox>,
    pub runtime: Runtime,
    pub accounts: Arc<dyn Accounts>,
    pub activity: ActivityService,
    pub balances: BalanceService,
    pub categories: CategoryService,
    pub expenses: ExpenseService,
    pub friends: FriendService,
    pub groups: GroupService,
    pub imports: ImportService,
    pub invites: InviteService,
    pub people: PersonService,
    pub reminders: ReminderService,
    pub signup: SignupService,
    pub stats: StatsService,
}

impl World {
    /// A server on 15 March 2026 whose host only takes invited people.
    pub async fn new(pool: PgPool) -> Self {
        Self::with_mode(pool, Mode::Invite).await
    }

    pub async fn with_mode(pool: PgPool, mode: Mode) -> Self {
        prepare(&pool, true).await.expect("migrations");
        let clock = Arc::new(Hands(Mutex::new(
            "2026-03-15T12:00:00Z".parse().expect("time"),
        )));
        let outbox = Arc::new(Outbox::default());
        let runtime = Runtime {
            store: Arc::new(SqlxStore::new(pool.clone())),
            notifier: outbox.clone(),
            clock: clock.clone(),
            app_name: "Fairshare".into(),
            base_url: "https://fairshare.example.com".into(),
        };
        let accounts: Arc<dyn Accounts> = Arc::new(Directory(pool.clone()));
        let policy = Policy {
            mode,
            allowed: Vec::new(),
        };
        Self {
            activity: ActivityService::new(runtime.clone()),
            balances: BalanceService::new(runtime.clone()),
            categories: CategoryService::new(runtime.clone()),
            expenses: ExpenseService::new(runtime.clone()),
            friends: FriendService::new(runtime.clone()),
            groups: GroupService::new(runtime.clone()),
            imports: ImportService::new(runtime.clone()),
            invites: InviteService::new(runtime.clone(), accounts.clone()),
            people: PersonService::new(runtime.clone(), true),
            reminders: ReminderService::new(runtime.clone()),
            signup: SignupService::new(runtime.clone(), accounts.clone(), policy),
            stats: StatsService::new(runtime.clone()),
            pool,
            clock,
            outbox,
            runtime,
            accounts,
        }
    }

    /// An account, waiting for approval or not, that has proved `<name>@example.com`.
    pub async fn account(&self, name: &str, pending: bool) -> Account {
        let id = Uuid::new_v4();
        let email = format!("{}@example.com", name.to_lowercase());
        sqlx::query(
            "INSERT INTO auth.users (created_at, updated_at, pending_since, email_verified_at, id,
               username, display_name, role, email)
             VALUES (now(), now(), CASE WHEN $4 THEN now() END, now(), $1, $2,
               '\\x00112233445566778899', 'user', $3)",
        )
        .bind(id)
        .bind(name)
        .bind(&email)
        .bind(pending)
        .execute(&self.pool)
        .await
        .expect("account");
        Account {
            id,
            email: Some(email),
            name: name.to_owned(),
        }
    }

    /// Someone who signed in with `<name>@example.com`.
    pub async fn sign_in(&self, name: &str) -> Uuid {
        let account = self.account(name, false).await;
        self.signup.enroll(&account).await.expect("person").id
    }

    /// Ada and Ben, who share the group Flat.
    pub async fn flat(pool: PgPool) -> (Self, Uuid, Uuid, Uuid) {
        let world = Self::new(pool).await;
        let ada = world.sign_in("Ada").await;
        let ben = world.sign_in("Ben").await;
        let flat = world.group(ada, "Flat", &["ben@example.com"]).await;
        world.outbox.take();
        (world, ada, ben, flat.group.id)
    }

    pub async fn group(&self, creator: Uuid, name: &str, emails: &[&str]) -> GroupView {
        let members = emails.iter().map(|email| Invitee {
            email: (*email).to_owned(),
            name: String::new(),
        });
        let input = NewGroup {
            patch: named(name),
            members: members.collect(),
            ..NewGroup::default()
        };
        self.groups.create(creator, input).await.expect("group")
    }

    /// 100.00 euros `payer` paid, shared evenly with `other`.
    pub async fn shared(&self, payer: Uuid, other: Uuid, group: Option<Uuid>) -> Expense {
        self.expenses
            .create(payer, even(group, payer, &[payer, other]))
            .await
            .expect("expense")
    }

    /// `from` gives `to` 50.00 euros.
    pub async fn pay(&self, from: Uuid, to: Uuid, group: Option<Uuid>) -> DomainResult<Expense> {
        let payment = PaymentInput {
            group,
            from,
            to,
            amount: 5000,
            currency: "EUR".to_owned(),
            ..PaymentInput::default()
        };
        self.expenses.record_payment(from, payment).await
    }

    pub async fn feed(&self, person: Uuid) -> Vec<Happening> {
        let filter = ActivityFilter {
            person,
            group: None,
            expense: None,
            page: ALL,
        };
        let page = self.activity.list(filter).await.expect("feed");
        let kinds = page.items.iter().map(|(entry, _)| entry.event.kind);
        kinds.collect()
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        let count = sqlx::query_scalar(sql).fetch_one(&self.pool).await;
        count.expect("count")
    }
}

pub fn named(name: &str) -> GroupPatch {
    GroupPatch {
        name: Some(name.to_owned()),
        ..GroupPatch::default()
    }
}

/// 100.00 euros on 1 March, paid by `payer` and shared evenly.
pub fn even(group: Option<Uuid>, payer: Uuid, people: &[Uuid]) -> ExpenseInput {
    let splits = people.iter().map(|person| SplitInput {
        person: *person,
        value: String::new(),
    });
    ExpenseInput {
        group,
        description: "Rent".to_owned(),
        currency: "EUR".to_owned(),
        total: 10_000,
        date: "2026-03-01".to_owned(),
        payers: vec![Payer {
            person: payer,
            amount: 10_000,
        }],
        splits: splits.collect(),
        ..ExpenseInput::default()
    }
}

pub fn filter(person: Uuid) -> ExpenseFilter {
    ExpenseFilter {
        person,
        group: None,
        friend: None,
        query: String::new(),
        category: String::new(),
        kind: None,
        from: None,
        to: None,
        deleted: false,
        page: ALL,
    }
}

/// The code of a refusal, or `ok`.
pub fn code<T>(result: &DomainResult<T>) -> String {
    match result {
        Ok(_) => "ok".to_owned(),
        Err(error) => error.code().to_owned(),
    }
}

pub const NOT_FOUND: &str = "ENTITY_NOT_FOUND";
pub const CONFLICT: &str = "CONFLICT";
pub const INVALID: &str = "VALIDATION_ERROR";
pub const LIMITED: &str = "RATE_LIMITED";
