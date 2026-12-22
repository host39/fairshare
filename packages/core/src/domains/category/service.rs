use std::collections::HashMap;

use uuid::Uuid;

use crate::domains::category::model::{Category, CategoryInput, MAX_CATEGORIES};
use crate::domains::expense::{BUILT_IN, built_in, is_custom};
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::{PaginatedResult, PaginationOptions};

#[derive(Clone)]
pub struct CategoryService {
    runtime: Runtime,
}

impl CategoryService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    /// The built-in categories, then those people made that `actor` may see.
    pub async fn list(
        &self,
        actor: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Category>> {
        let mut work = self.runtime.begin().await?;
        let mut categories: Vec<Category> = BUILT_IN.iter().map(Category::from).collect();
        categories.extend(work.db.visible_categories(actor).await?);
        Ok(PaginatedResult::slice(categories, page))
    }

    pub async fn create(&self, actor: Uuid, input: CategoryInput) -> DomainResult<Category> {
        let mut work = self.runtime.begin().await?;
        let category = create(&mut work, actor, input).await?;
        work.commit().await?;
        Ok(category)
    }

    pub async fn update(
        &self,
        actor: Uuid,
        id: &str,
        input: CategoryInput,
    ) -> DomainResult<Category> {
        let mut work = self.runtime.begin().await?;
        let mut category = owned(&mut work, actor, id).await?;
        category.apply(input, work.now)?;
        work.db.update_category(&category).await?;
        work.commit().await?;
        Ok(category)
    }

    pub async fn delete(&self, actor: Uuid, id: &str) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        delete(&mut work, actor, id).await?;
        work.commit().await
    }
}

/// Adds a category. Sending one twice makes it once, and sending one its owner deleted brings it
/// back with the new details, so a device that still has it can use it again.
pub async fn create(work: &mut Work, actor: Uuid, input: CategoryInput) -> DomainResult<Category> {
    let mut category = Category::new(actor, input, work.now)?;
    let saved = work.db.category(&category.id).await?;
    if let Some(saved) = &saved {
        if saved.owner != Some(actor) {
            return Err(DomainError::taken());
        }
        if saved.deleted_at.is_none() {
            return Ok(saved.clone());
        }
    }
    if work.db.owned_categories(actor).await? >= MAX_CATEGORIES {
        return Err(DomainError::conflict(format!(
            "You can keep up to {MAX_CATEGORIES} categories of your own."
        )));
    }
    if let Some(saved) = saved {
        category.created_at = saved.created_at;
        work.db.update_category(&category).await?;
    } else if !work.db.insert_category(&category).await? {
        // A request with the same id saved its category first.
        return owned(work, actor, &category.id)
            .await
            .map_err(|_| DomainError::taken());
    }
    Ok(category)
}

pub async fn delete(work: &mut Work, actor: Uuid, id: &str) -> DomainResult<()> {
    let mut category = owned(work, actor, id).await?;
    category.deleted_at = Some(work.now);
    category.updated_at = work.now;
    work.db.update_category(&category).await
}

/// The actor's own category. Someone else's and a deleted one are not found.
async fn owned(work: &mut Work, actor: Uuid, id: &str) -> DomainResult<Category> {
    work.db
        .category(id)
        .await?
        .filter(|category| category.owner == Some(actor) && category.deleted_at.is_none())
        .ok_or_else(|| DomainError::not_found("Category"))
}

/// The names of the categories among `ids`. A missing one was deleted.
pub async fn names<'a>(
    work: &mut Work,
    ids: impl IntoIterator<Item = &'a str>,
) -> DomainResult<HashMap<String, String>> {
    let (custom, known): (Vec<&str>, Vec<&str>) = ids.into_iter().partition(|id| is_custom(id));
    let custom: Vec<String> = custom.into_iter().map(str::to_owned).collect();
    let mut names: HashMap<String, String> = known
        .into_iter()
        .filter_map(built_in)
        .map(|category| (category.id.to_owned(), category.name.to_owned()))
        .collect();
    let custom = work.db.categories(&custom).await?;
    names.extend(custom.into_iter().map(|found| (found.id, found.name)));
    Ok(names)
}
