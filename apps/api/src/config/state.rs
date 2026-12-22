use std::sync::Arc;

use fairshare_core::Runtime;
use fairshare_core::domains::activity::ActivityService;
use fairshare_core::domains::assist::AssistService;
use fairshare_core::domains::balance::BalanceService;
use fairshare_core::domains::category::CategoryService;
use fairshare_core::domains::encryption::EncryptionService;
use fairshare_core::domains::expense::ExpenseService;
use fairshare_core::domains::friend::FriendService;
use fairshare_core::domains::group::GroupService;
use fairshare_core::domains::import::ImportService;
use fairshare_core::domains::invite::InviteService;
use fairshare_core::domains::person::PersonService;
use fairshare_core::domains::push::{PushSender, PushService};
use fairshare_core::domains::rates::{RateSource, RatesService};
use fairshare_core::domains::receipt::ReceiptService;
use fairshare_core::domains::reminder::ReminderService;
use fairshare_core::domains::sealed::SealedService;
use fairshare_core::domains::signup::SignupService;
use fairshare_core::domains::stats::StatsService;
use fairshare_core::ports::accounts::Accounts;
use fairshare_core::ports::assistant::Assistant;
use fairshare_core::ports::blobs::BlobStore;
use fairshare_core::ports::vaults::Vaults;
use fairshare_database::DbPool;
use fairshare_middleware::{AuthAccounts, ClientAddress};

use crate::config::AppConfig;

/// Shared state handed to every handler via `State<AppState>`.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: DbPool,
    pub accounts: Arc<AuthAccounts>,
    pub address: ClientAddress,
    pub services: Services,
}

/// What the services run on, besides the database.
pub struct Adapters {
    pub accounts: Arc<dyn Accounts>,
    pub blobs: Arc<dyn BlobStore>,
    pub assistant: Option<Arc<dyn Assistant>>,
    pub rates: Option<Arc<dyn RateSource>>,
    pub push: Option<Arc<dyn PushSender>>,
    pub vaults: Arc<dyn Vaults>,
}

/// The use cases that handlers and jobs call.
#[derive(Clone)]
pub struct Services {
    pub runtime: Runtime,
    pub activity: ActivityService,
    pub assist: AssistService,
    pub balances: BalanceService,
    pub categories: CategoryService,
    pub encryption: EncryptionService,
    pub expenses: ExpenseService,
    pub friends: FriendService,
    pub groups: GroupService,
    pub import: ImportService,
    pub invites: InviteService,
    pub people: PersonService,
    pub push: PushService,
    pub rates: RatesService,
    pub receipts: ReceiptService,
    pub reminders: ReminderService,
    pub sealed: SealedService,
    pub signup: SignupService,
    pub stats: StatsService,
}

impl Services {
    pub fn new(config: &AppConfig, runtime: &Runtime, adapters: Adapters) -> Self {
        let Adapters {
            accounts,
            blobs,
            assistant,
            rates,
            push,
            vaults,
        } = adapters;
        let new = || runtime.clone();
        let sealed = SealedService::new(new(), vaults, blobs.clone());
        let receipts = ReceiptService::new(new(), blobs, assistant.clone());
        let rates = RatesService::new(new(), rates);
        Self {
            runtime: new(),
            activity: ActivityService::new(new()),
            assist: AssistService::new(new(), assistant, receipts.clone(), rates.clone()),
            balances: BalanceService::new(new()),
            categories: CategoryService::new(new()),
            encryption: EncryptionService::new(new(), sealed.clone()),
            expenses: ExpenseService::new(new()),
            friends: FriendService::new(new()),
            groups: GroupService::new(new()),
            import: ImportService::new(new()),
            invites: InviteService::new(new(), accounts.clone()),
            people: PersonService::new(new(), config.gravatar),
            push: PushService::new(new(), push, config.push.allow_private),
            rates,
            receipts,
            reminders: ReminderService::new(new()),
            sealed,
            signup: SignupService::new(new(), accounts, config.signup.clone()),
            stats: StatsService::new(new()),
        }
    }
}
