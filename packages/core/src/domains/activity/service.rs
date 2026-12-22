use std::collections::HashSet;

use uuid::Uuid;

use crate::domains::activity::model::{Activity, Event};
use crate::domains::activity::repository::ActivityFilter;
use crate::domains::person::{self, Person};
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::DomainResult;
use crate::shared::types::PaginatedResult;

/// Reads the feed.
#[derive(Clone)]
pub struct ActivityService {
    runtime: Runtime,
}

impl ActivityService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    /// A page of the feed, each entry with whoever did it.
    pub async fn list(
        &self,
        filter: ActivityFilter,
    ) -> DomainResult<PaginatedResult<(Activity, Person)>> {
        let mut work = self.runtime.begin().await?;
        let page = work.db.activities(filter).await?;
        let actors: Vec<Uuid> = page.items.iter().map(|entry| entry.event.actor).collect();
        let people = person::index(&mut work, &actors).await?;
        let items = page
            .items
            .into_iter()
            .filter_map(|entry| {
                let actor = people.get(&entry.event.actor)?.clone();
                Some((entry, actor))
            })
            .collect();
        Ok(PaginatedResult {
            items,
            total: page.total,
        })
    }
}

/// Puts `event` in the feed of everyone it involves.
pub async fn record(work: &mut Work, mut event: Event) -> DomainResult<()> {
    event.involved.push(event.actor);
    let mut seen = HashSet::new();
    event.involved.retain(|id| seen.insert(*id));
    let activity = Activity {
        id: Uuid::new_v4(),
        event,
        created_at: work.now,
    };
    work.db.insert_activity(&activity).await
}
