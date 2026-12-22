use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::category::model::Category;
use crate::shared::errors::DomainResult;

#[async_trait]
pub trait CategoryRepository {
    /// `false`, and nothing saved, when the id is taken.
    async fn insert_category(&mut self, category: &Category) -> DomainResult<bool>;
    /// The category, also when it is deleted.
    async fn category(&mut self, id: &str) -> DomainResult<Option<Category>>;
    async fn update_category(&mut self, category: &Category) -> DomainResult<()>;
    /// How many categories `owner` keeps. Holds the count until the transaction ends.
    async fn owned_categories(&mut self, owner: Uuid) -> DomainResult<usize>;
    /// The categories of `person` and those of the expenses they can see, by name, without
    /// deleted ones.
    async fn visible_categories(&mut self, person: Uuid) -> DomainResult<Vec<Category>>;
    /// The categories among `ids` that are not deleted.
    async fn categories(&mut self, ids: &[String]) -> DomainResult<Vec<Category>>;
}
