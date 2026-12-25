use rsauth::vault::VaultError;
use serde::Serialize;

/// What went wrong, with a name the app decides by.
#[derive(Debug, Serialize)]
pub struct Failure {
    name: &'static str,
    message: String,
    /// Whose key it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<String>,
}

impl Failure {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self {
            name: "Invalid",
            message: message.into(),
            account: None,
        }
    }

    pub fn ended() -> Self {
        Self {
            name: "Ended",
            message: "the key's end is signed, which the person has to confirm".to_owned(),
            account: None,
        }
    }
}

impl From<VaultError> for Failure {
    fn from(error: VaultError) -> Self {
        let name = match &error {
            VaultError::WeakPassphrase(_) => "WeakPassphrase",
            VaultError::RecoveryTypo => "RecoveryTypo",
            VaultError::WrongSecret => "WrongSecret",
            VaultError::Seal => "Forged",
            VaultError::Rollback => "Rollback",
            VaultError::Unproven => "Unproven",
            VaultError::OtherKey => "OtherKey",
            VaultError::MissingSlot => "MissingSlot",
            VaultError::Damaged => "Damaged",
            VaultError::Untrusted(_) => "Untrusted",
            VaultError::KeyChanged(_) => "KeyChanged",
            VaultError::UnknownScheme(_)
            | VaultError::UnknownVaultScheme(_)
            | VaultError::UnknownAlgorithm(_) => "Unknown",
            _ => "Invalid",
        };
        let account = match &error {
            VaultError::Untrusted(account) | VaultError::KeyChanged(account) => {
                Some(account.clone())
            }
            _ => None,
        };
        Self {
            name,
            message: error.to_string(),
            account,
        }
    }
}

/// Says where a request does not fit, never what it held.
impl From<serde_json::Error> for Failure {
    fn from(error: serde_json::Error) -> Self {
        Self::invalid(format!("the request does not fit ({:?})", error.classify()))
    }
}
