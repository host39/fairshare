//! RSAuth's key vaults and groups, as the domain sees them: who may use which key. The keys
//! themselves only open on the devices of their people.

use async_trait::async_trait;
use fairshare_core::ports::vaults::{Place, Vaults};
use fairshare_core::{DomainError, DomainResult};
use rsauth::{AuthError, GroupId, RsAuth, UserId};
use uuid::Uuid;

#[derive(Clone)]
pub struct AuthVaults(RsAuth);

impl AuthVaults {
    pub fn new(auth: RsAuth) -> Self {
        Self(auth)
    }
}

fn off() -> DomainError {
    DomainError::unavailable(
        "Encryption is turned off on this server.",
        "ENCRYPTION_UNAVAILABLE",
    )
}

fn broken(error: AuthError) -> DomainError {
    DomainError::internal("middleware.vaults.failed", error)
}

fn named(id: Uuid) -> DomainResult<GroupId> {
    GroupId::parse(&id.to_string(), "group").map_err(broken)
}

#[async_trait]
impl Vaults for AuthVaults {
    async fn own(&self, account: Uuid) -> DomainResult<Option<Place>> {
        let vault = self.0.vault().ok_or_else(off)?;
        let status = vault.status(UserId::from(account)).await.map_err(broken)?;
        Ok(status.map(|status| Place {
            kid: status.kid.as_str().to_owned(),
            is_manager: true,
        }))
    }

    async fn shared(&self, group: Uuid, account: Uuid) -> DomainResult<Option<Place>> {
        let sharing = self.0.sharing().ok_or_else(off)?;
        let place = sharing
            .membership(named(group)?, UserId::from(account))
            .await
            .map_err(broken)?;
        Ok(place.map(|place| Place {
            kid: place.kid.as_str().to_owned(),
            is_manager: place.manager,
        }))
    }

    async fn forget(&self, group: Uuid) -> DomainResult<()> {
        let sharing = self.0.sharing().ok_or_else(off)?;
        sharing
            .remove(named(group)?)
            .await
            .map(|_| ())
            .map_err(broken)
    }
}
