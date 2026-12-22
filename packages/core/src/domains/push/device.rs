use std::str::FromStr;

use base64::Engine;
use base64::prelude::{BASE64_STANDARD_NO_PAD, BASE64_URL_SAFE_NO_PAD};
use jiff::Timestamp;
use url::{Host, Url};
use uuid::Uuid;

use crate::domains::push::address::is_blocked;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::text;

const MAX_ENDPOINT: usize = 2048;
const MAX_LABEL: usize = 80;

/// How messages reach a device. Both are standard Web Push. It tells people which device is
/// which.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform {
    /// A browser's own push service.
    Web,
    /// An Android phone through a distributor such as ntfy.
    UnifiedPush,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::UnifiedPush => "unifiedpush",
        }
    }
}

impl FromStr for Platform {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "" | "web" => Ok(Self::Web),
            "unifiedpush" => Ok(Self::UnifiedPush),
            _ => Err(DomainError::invalid(
                "platform",
                "Platform must be web or unifiedpush.",
            )),
        }
    }
}

/// A device that gets push messages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub id: Uuid,
    pub person: Uuid,
    /// The sign-in that registered it. It goes when that ends.
    pub session: Uuid,
    /// Where the push service takes messages for it. Whoever knows it can write to the device, so
    /// only its owner sees it.
    pub endpoint: String,
    /// The device's public key and secret for encryption (RFC 8291).
    pub key: Vec<u8>,
    pub secret: Vec<u8>,
    pub platform: Platform,
    pub label: String,
    pub created_at: Timestamp,
    pub last_success_at: Option<Timestamp>,
    /// How many deliveries failed since the last that worked.
    pub failures: u32,
}

/// A device as it registers itself. The keys are base64.
#[derive(Clone, Debug, Default)]
pub struct DeviceInput {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub platform: String,
    pub label: String,
}

impl Device {
    pub fn new(
        person: Uuid,
        session: Uuid,
        input: &DeviceInput,
        allow_private: bool,
        now: Timestamp,
    ) -> DomainResult<Self> {
        let key = decode(&input.p256dh)
            .filter(|key| key.len() == 65 && key[0] == 4)
            .ok_or_else(|| {
                DomainError::invalid(
                    "keys.p256dh",
                    "The p256dh key must be an uncompressed P-256 public key.",
                )
            })?;
        let secret = decode(&input.auth)
            .filter(|secret| secret.len() == 16)
            .ok_or_else(|| {
                DomainError::invalid("keys.auth", "The auth secret must be 16 bytes.")
            })?;
        Ok(Self {
            id: Uuid::new_v4(),
            person,
            session,
            endpoint: endpoint(&input.endpoint, allow_private)?,
            key,
            secret,
            platform: input.platform.trim().parse()?,
            label: text::squash(&input.label).chars().take(MAX_LABEL).collect(),
            created_at: now,
            last_success_at: None,
            failures: 0,
        })
    }
}

/// Checks an address. Only numbers written into it are judged here. The sender judges what a name
/// leads to, every time it sends.
fn endpoint(text: &str, allow_private: bool) -> DomainResult<String> {
    let text = text.trim();
    let url = Url::parse(text)
        .ok()
        .filter(|url| url.scheme() == "https" && text.len() <= MAX_ENDPOINT);
    let blocked = match url.as_ref().and_then(Url::host) {
        None => {
            return Err(DomainError::invalid(
                "endpoint",
                "The push endpoint must be an https URL.",
            ));
        }
        Some(Host::Ipv4(address)) => is_blocked(address.into(), allow_private),
        Some(Host::Ipv6(address)) => is_blocked(address.into(), allow_private),
        Some(Host::Domain(_)) => false,
    };
    if blocked {
        return Err(DomainError::invalid(
            "endpoint",
            "The push endpoint must not be a private or local address.",
        ));
    }
    Ok(text.to_owned())
}

/// Browsers send base64url. Some distributors send the standard alphabet.
fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim().trim_end_matches('=');
    BASE64_URL_SAFE_NO_PAD
        .decode(text)
        .or_else(|_| BASE64_STANDARD_NO_PAD.decode(text))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> DeviceInput {
        let mut key = [7; 65];
        key[0] = 4;
        DeviceInput {
            endpoint: "https://push.example.com/abc".to_owned(),
            p256dh: BASE64_URL_SAFE_NO_PAD.encode(key),
            auth: format!("{}==", BASE64_URL_SAFE_NO_PAD.encode([1; 16])),
            platform: String::new(),
            label: "x".repeat(100),
        }
    }

    fn device(input: &DeviceInput, allow_private: bool) -> DomainResult<Device> {
        let id = Uuid::nil();
        Device::new(id, id, input, allow_private, Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn checks_a_device() -> DomainResult<()> {
        let device = device(&input(), false)?;
        assert_eq!(device.platform, Platform::Web);
        assert_eq!((device.label.len(), device.secret.len()), (80, 16));
        Ok(())
    }

    #[test]
    fn refuses_bad_devices() {
        let bad = |change: fn(&mut DeviceInput)| {
            let mut input = input();
            change(&mut input);
            input
        };
        for (field, input) in [
            ("endpoint", bad(|input| input.endpoint.clear())),
            (
                "endpoint",
                bad(|input| input.endpoint = "http://push.example.com".into()),
            ),
            (
                "endpoint",
                bad(|input| input.endpoint = "https://127.0.0.1/x".into()),
            ),
            (
                "endpoint",
                bad(|input| input.endpoint = "https://2130706433/x".into()),
            ),
            (
                "endpoint",
                bad(|input| input.endpoint = "https://[::1]/x".into()),
            ),
            ("keys.p256dh", bad(|input| input.p256dh = "BA".into())),
            ("keys.auth", bad(|input| input.auth = "?".into())),
            ("platform", bad(|input| input.platform = "apns".into())),
        ] {
            let refused = device(&input, false);
            assert!(
                matches!(&refused, Err(DomainError::Validation { field: Some(name), .. }) if name == field),
                "{field}: {refused:?}"
            );
        }
        let local = bad(|input| input.endpoint = "https://192.168.1.4/x".into());
        assert!(device(&local, true).is_ok());
    }
}
