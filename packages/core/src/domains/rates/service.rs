use std::sync::Arc;

use async_trait::async_trait;
use futures_util::lock::Mutex;
use jiff::SignedDuration;

use crate::domains::rates::table::RateTable;
use crate::ports::store::Runtime;
use crate::shared::errors::DomainResult;

/// How old rates may get before new ones are fetched. Providers publish once a day.
const FRESH: SignedDuration = SignedDuration::from_hours(12);

#[async_trait]
pub trait RateRepository {
    async fn rate_table(&mut self) -> DomainResult<Option<RateTable>>;
    async fn save_rate_table(&mut self, table: &RateTable) -> DomainResult<()>;
}

/// Fetches the current rates.
#[async_trait]
pub trait RateSource: Send + Sync {
    async fn fetch(&self) -> DomainResult<RateTable>;
}

#[derive(Clone)]
pub struct RatesService {
    runtime: Runtime,
    /// `None` when the host turned rates off.
    source: Option<Arc<dyn RateSource>>,
    fetching: Arc<Mutex<()>>,
}

impl RatesService {
    pub fn new(runtime: Runtime, source: Option<Arc<dyn RateSource>>) -> Self {
        Self {
            runtime,
            source,
            fetching: Arc::default(),
        }
    }

    /// The newest rates. While the provider is down these are old ones, or `None` without any.
    pub async fn latest(&self) -> DomainResult<Option<RateTable>> {
        let Some(source) = &self.source else {
            return Ok(None);
        };
        match self.refresh_from(source.as_ref()).await {
            Ok(table) => Ok(Some(table)),
            Err(error) => {
                tracing::error!(
                    error = &error as &dyn std::error::Error,
                    "rates.refresh.failed"
                );
                self.saved().await
            }
        }
    }

    /// Fetches new rates when the saved ones are old, so requests rarely wait for the provider.
    pub async fn refresh(&self) -> DomainResult<()> {
        match &self.source {
            Some(source) => self.refresh_from(source.as_ref()).await.map(|_| ()),
            None => Ok(()),
        }
    }

    async fn refresh_from(&self, source: &dyn RateSource) -> DomainResult<RateTable> {
        // One at a time: whoever waited finds the rates the other one saved.
        let _one = self.fetching.lock().await;
        if let Some(table) = self.saved().await?
            && self.runtime.now().duration_since(table.fetched) < FRESH
        {
            return Ok(table);
        }
        let table = source.fetch().await?;
        let mut work = self.runtime.begin().await?;
        work.db.save_rate_table(&table).await?;
        work.commit().await?;
        Ok(table)
    }

    async fn saved(&self) -> DomainResult<Option<RateTable>> {
        self.runtime.begin().await?.db.rate_table().await
    }
}
