use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::person::model::Person;
use crate::shared::errors::DomainResult;

#[async_trait]
pub trait PersonRepository {
    async fn person(&mut self, id: Uuid) -> DomainResult<Option<Person>>;
    async fn person_by_account(&mut self, account: Uuid) -> DomainResult<Option<Person>>;
    async fn person_by_email(&mut self, email: &str) -> DomainResult<Option<Person>>;
    /// The people among `ids`, by name.
    async fn people(&mut self, ids: &[Uuid]) -> DomainResult<Vec<Person>>;
    async fn people_by_account(&mut self, accounts: &[Uuid]) -> DomainResult<Vec<Person>>;
    /// The accounts of everyone who has one.
    async fn accounts(&mut self) -> DomainResult<Vec<Uuid>>;
    /// `false`, and nothing saved, when the id, email or account is taken.
    async fn insert_person(&mut self, person: &Person) -> DomainResult<bool>;
    async fn update_person(&mut self, person: &Person) -> DomainResult<()>;
    /// How many people `creator` added who are still known only by name. Holds the count until
    /// the transaction ends, so people added at the same time count each other.
    async fn placeholders(&mut self, creator: Uuid) -> DomainResult<u32>;
}
