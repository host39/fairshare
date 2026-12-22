//! The composition root: configuration, logger, schema, sign-in, adapters and services, in the
//! order they need each other.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use fairshare_core::domains::push::PushSender;
use fairshare_core::domains::rates::RateSource;
use fairshare_core::ports::assistant::Assistant;
use fairshare_core::ports::blobs::BlobStore;
use fairshare_core::ports::clock::SystemClock;
use fairshare_core::{BoxError, DomainResult, Runtime};
use fairshare_database::operations::migrate;
use fairshare_database::{
    DbConfig, DbPool, Env, SqlxBlobStore, SqlxStore, create_pool, ensure_vapid_key,
};
use fairshare_logger::LoggerOptions;
use fairshare_middleware::{AuthAccounts, AuthVaults};
use fairshare_notifications::{Delivery, Mailer, VapidKey, WebPush, outbox};
use fairshare_providers::{AnthropicModel, HttpRates, OpenAiCompatible};
use fairshare_storage::{LocalBlobs, S3Blobs};
use rsauth::smtp::{SmtpConfig, SmtpMailer};
use rsauth::{AuthConfig, RsAuth};
use tokio::task::JoinHandle;

use crate::config::{
    Adapters, AiConfig, AiProvider, AppConfig, BlobConfig, PushConfig, Secret, Services, auth_vars,
};
use crate::helpers::jobs::Jobs;
use crate::{AppDependencies, create_app};

/// How long queued notifications may take once the server stops. Together with the time open
/// requests get, it stays below the 10 seconds `docker stop` waits.
const DELIVERY_LIMIT: Duration = Duration::from_millis(1500);

pub struct ApiContext {
    pub config: AppConfig,
    pub app: Router,
    pub db: DbPool,
    pub jobs: Jobs,
    auth_db: DbPool,
    delivery: Delivery,
}

/// Makes rustls's aws-lc-rs provider, with the hybrid post-quantum key exchange first, the
/// process default. The email, AI and push clients take the default. Does nothing when a provider
/// is already installed.
pub fn install_tls() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

impl ApiContext {
    /// Builds the context from the process environment. Must run inside a Tokio runtime, and the
    /// database must answer.
    pub async fn create() -> Result<Self, BoxError> {
        let env = Env::load();
        let config = AppConfig::parse(&env)?;
        fairshare_logger::init(LoggerOptions {
            environment: config.environment,
            level: config.log_level,
        })?;
        Self::build(config, &env).await
    }

    async fn build(config: AppConfig, env: &Env) -> Result<Self, BoxError> {
        install_tls();
        let (own, shared) = split(&config.db);
        let db = create_pool(&own);
        migrate::prepare(&db, config.auto_migrate).await?;

        let vars = auth_vars(env, &config.app_name, &config.base_url);
        let smtp = SmtpConfig::parse(&vars)?;
        let auth_db = create_pool(&shared);
        let auth = auth(&auth_db, AuthConfig::parse(&vars)?, smtp.as_ref()).await?;

        let (outbox, inbox) = outbox();
        let runtime = Runtime {
            store: Arc::new(SqlxStore::new(db.clone())),
            notifier: Arc::new(outbox),
            clock: Arc::new(SystemClock),
            app_name: config.app_name.as_str().into(),
            base_url: config.public_url().into(),
        };
        let accounts = Arc::new(AuthAccounts::new(auth.clone()));
        let services = Services::new(
            &config,
            &runtime,
            Adapters {
                accounts: accounts.clone(),
                blobs: blobs(&config.blobs, &db).await?,
                assistant: config.ai.as_ref().map(assistant).transpose()?,
                rates: rates(config.ai.as_ref())?,
                push: push(&db, &config.push).await,
                vaults: Arc::new(AuthVaults::new(auth.clone())),
            },
        );
        let delivery = inbox.deliver(
            accounts.clone(),
            mailer(&config, smtp.as_ref())?,
            services.push.clone(),
        );
        let jobs = Jobs {
            services: services.clone(),
            auth: auth.clone(),
        };
        let app = create_app(AppDependencies {
            config: config.clone(),
            db: db.clone(),
            auth,
            accounts,
            services,
        });
        Ok(Self {
            config,
            app,
            db,
            jobs,
            auth_db,
            delivery,
        })
    }

    /// Stops the jobs, delivers what is queued and closes the database.
    pub async fn close(self, jobs: JoinHandle<()>) {
        jobs.abort();
        self.delivery.finish(DELIVERY_LIMIT).await;
        self.auth_db.close().await;
        self.db.close().await;
    }
}

/// The application's connections and RSAuth's. They are apart because a request may hold one of
/// its own while it asks RSAuth something, and on one full pool such requests would wait for each
/// other.
fn split(config: &DbConfig) -> (DbConfig, DbConfig) {
    let shared = DbConfig {
        pool_max: (config.pool_max / 3).max(2),
        ..config.clone()
    };
    let own = DbConfig {
        pool_max: config.pool_max.saturating_sub(shared.pool_max).max(2),
        ..config.clone()
    };
    (own, shared)
}

async fn auth(
    db: &DbPool,
    config: AuthConfig,
    smtp: Option<&SmtpConfig>,
) -> Result<RsAuth, BoxError> {
    let mut builder = RsAuth::builder().pool(db.clone()).config(config);
    if let Some(smtp) = smtp {
        builder = builder.mailer(Arc::new(SmtpMailer::start(smtp).await?));
    }
    Ok(builder.build().await?)
}

async fn blobs(config: &BlobConfig, db: &DbPool) -> DomainResult<Arc<dyn BlobStore>> {
    Ok(match config {
        BlobConfig::Local(dir) => Arc::new(LocalBlobs::open(dir.clone()).await?),
        BlobConfig::Postgres => Arc::new(SqlxBlobStore::new(db.clone())),
        BlobConfig::S3(s3) => {
            if let Some(url) = s3.endpoint.as_ref().filter(|url| url.scheme() == "http") {
                tracing::warn!(endpoint = %url, "api.storage.unencrypted");
            }
            Arc::new(S3Blobs::new(s3.as_ref().clone())?)
        }
    })
}

fn assistant(config: &AiConfig) -> DomainResult<Arc<dyn Assistant>> {
    let key = config.key.as_ref().map(|key| key.expose().to_owned());
    let base = config.base_url.as_ref().map(url::Url::as_str);
    Ok(match config.provider {
        AiProvider::Anthropic => Arc::new(AnthropicModel::new(
            key.unwrap_or_default(),
            base,
            config.model.clone(),
            config.effort,
        )?),
        AiProvider::OpenAi => Arc::new(OpenAiCompatible::new(
            base.unwrap_or_default(),
            key,
            config.model.clone().unwrap_or_default(),
        )?),
    })
}

/// Rates only convert what AI read in another currency, so nothing is fetched while AI is off.
fn rates(config: Option<&AiConfig>) -> DomainResult<Option<Arc<dyn RateSource>>> {
    let Some(url) = config.and_then(|config| config.rates_url.clone()) else {
        return Ok(None);
    };
    Ok(Some(Arc::new(HttpRates::new(url)?)))
}

/// Web Push with the operator's key or one the database keeps. The server also runs without push,
/// so a failure only turns it off.
async fn push(db: &DbPool, config: &PushConfig) -> Option<Arc<dyn PushSender>> {
    match web_push(db, config).await {
        Ok(sender) => Some(Arc::new(sender)),
        Err(error) => {
            tracing::error!(error = %error, "api.push.disabled");
            None
        }
    }
}

async fn web_push(db: &DbPool, config: &PushConfig) -> Result<WebPush, BoxError> {
    let key = match &config.keys {
        Some((public, private)) => VapidKey::parse(public, private.expose())?,
        None => {
            let candidate = VapidKey::generate().map_err(|_| "no random numbers")?;
            VapidKey::from_bytes(&ensure_vapid_key(db, &candidate).await?)?
        }
    };
    Ok(WebPush::new(
        key,
        config.subject.clone(),
        config.allow_private,
    )?)
}

fn mailer(config: &AppConfig, smtp: Option<&SmtpConfig>) -> DomainResult<Option<Mailer>> {
    let (Some(mail), Some(smtp)) = (&config.mail, smtp) else {
        tracing::warn!("api.mail.disabled");
        return Ok(None);
    };
    let server = mail
        .url
        .as_ref()
        .map(|url| (Secret::expose(url), mail.timeout));
    Mailer::new(
        config.app_name.clone(),
        smtp.from(),
        smtp.reply_to(),
        server,
    )
    .map(Some)
}
