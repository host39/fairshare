use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use jiff::{SignedDuration, Timestamp};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::shared::errors::{DomainError, DomainResult};

/// How long a link works.
pub const TTL: SignedDuration = SignedDuration::from_hours(14 * 24);
/// How many usable links a group can have.
pub const MAX_ACTIVE: usize = 20;

/// A link to a group. Only a hash of its token is kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invite {
    pub id: Uuid,
    pub group: Uuid,
    pub created_by: Uuid,
    pub token_hash: [u8; 32],
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
}

impl Invite {
    /// A new link and its token.
    pub fn new(group: Uuid, created_by: Uuid, now: Timestamp) -> DomainResult<(Self, String)> {
        let mut random = [0; 32];
        getrandom::fill(&mut random)
            .map_err(|error| DomainError::internal("invites.token.random.failed", error))?;
        let token = BASE64_URL_SAFE_NO_PAD.encode(random);
        let invite = Self {
            id: Uuid::new_v4(),
            group,
            created_by,
            token_hash: Self::hash(&token),
            expires_at: now + TTL,
            created_at: now,
        };
        Ok((invite, token))
    }

    pub fn hash(token: &str) -> [u8; 32] {
        Sha256::digest(token.as_bytes()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_a_hash() -> DomainResult<()> {
        let make = || Invite::new(Uuid::nil(), Uuid::nil(), Timestamp::UNIX_EPOCH);
        let (invite, token) = make()?;
        assert_eq!(token.len(), 43);
        assert_eq!(invite.token_hash, Invite::hash(&token));
        assert_eq!(invite.expires_at.duration_since(invite.created_at), TTL);
        assert_ne!(make()?.1, token);
        Ok(())
    }
}
