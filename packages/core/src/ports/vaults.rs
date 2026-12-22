use async_trait::async_trait;
use uuid::Uuid;

use crate::shared::errors::DomainResult;

/// What an account may do in a space of encrypted records, and the key it has to use there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    /// The current key. Records under any other are refused.
    pub kid: String,
    /// Whether the account decides who is in the space.
    pub is_manager: bool,
}

/// The encryption keys of accounts and groups, which the authentication library keeps without
/// being able to use them.
#[async_trait]
pub trait Vaults: Send + Sync {
    /// The key of the account's own records. `None` when it has no vault.
    async fn own(&self, account: Uuid) -> DomainResult<Option<Place>>;
    /// The account's place in a group that shares a key. `None` when it is not in it.
    async fn shared(&self, group: Uuid, account: Uuid) -> DomainResult<Option<Place>>;
    /// Forgets the key of a group. Succeeds when there is none.
    async fn forget(&self, group: Uuid) -> DomainResult<()>;
}
