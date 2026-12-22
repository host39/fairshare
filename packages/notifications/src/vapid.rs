use aws_lc_rs::agreement::{ECDH_P256, PrivateKey};
use aws_lc_rs::encoding::{AsBigEndian, EcPrivateKeyBin};
use aws_lc_rs::error::Unspecified;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64;
use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use url::Url;

/// Push services take at most 24 hours.
const VALID: SignedDuration = SignedDuration::from_hours(12);

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("the private key must be 32 base64url bytes")]
    Private,
    #[error("the public key does not belong to the private key")]
    Mismatch,
}

/// The key that tells push services which server sends (RFC 8292). Devices subscribe with its
/// public half, so a new key means that everyone subscribes again.
pub struct VapidKey {
    pair: EcdsaKeyPair,
    public: String,
}

impl VapidKey {
    /// New private key bytes, for [`VapidKey::from_bytes`].
    pub fn generate() -> Result<Vec<u8>, Unspecified> {
        let key: EcPrivateKeyBin<'_> = PrivateKey::generate(&ECDH_P256)?.as_be_bytes()?;
        Ok(key.as_ref().to_vec())
    }

    pub fn from_bytes(private: &[u8]) -> Result<Self, KeyError> {
        let public = PrivateKey::from_private_key(&ECDH_P256, private)
            .ok()
            .and_then(|key| key.compute_public_key().ok())
            .ok_or(KeyError::Private)?;
        let pair = EcdsaKeyPair::from_private_key_and_public_key(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            private,
            public.as_ref(),
        )
        .map_err(|_| KeyError::Private)?;
        Ok(Self {
            pair,
            public: BASE64.encode(public.as_ref()),
        })
    }

    /// The pair as tools print it, both base64url.
    pub fn parse(public: &str, private: &str) -> Result<Self, KeyError> {
        let private = BASE64
            .decode(private.trim_end_matches('='))
            .map_err(|_| KeyError::Private)?;
        let key = Self::from_bytes(&private)?;
        if key.public == public.trim_end_matches('=') {
            Ok(key)
        } else {
            Err(KeyError::Mismatch)
        }
    }

    pub(crate) fn public(&self) -> &str {
        &self.public
    }

    /// The `Authorization` header for a message to `endpoint`.
    pub(crate) fn authorization(
        &self,
        endpoint: &Url,
        subject: &str,
        now: Timestamp,
    ) -> Result<String, Unspecified> {
        let encode = |value: serde_json::Value| BASE64.encode(value.to_string());
        let header = encode(json!({"typ": "JWT", "alg": "ES256"}));
        let claims = encode(json!({
            "aud": endpoint.origin().ascii_serialization(),
            "exp": (now + VALID).as_second(),
            "sub": subject,
        }));
        let token = format!("{header}.{claims}");
        let signature = self.pair.sign(&SystemRandom::new(), token.as_bytes())?;
        let signature = BASE64.encode(signature.as_ref());
        Ok(format!("vapid t={token}.{signature}, k={}", self.public))
    }
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
    use fairshare_core::BoxError;

    use super::*;

    #[test]
    fn signs_for_the_push_service() -> Result<(), BoxError> {
        let key = VapidKey::from_bytes(&VapidKey::generate()?)?;
        let endpoint = Url::parse("https://push.example.com:8443/abc?x=1")?;
        let header = key.authorization(&endpoint, "mailto:a@example.com", Timestamp::UNIX_EPOCH)?;
        let token = header.strip_prefix("vapid t=").ok_or("no token")?;
        let (token, public) = token.split_once(", k=").ok_or("no key")?;
        assert_eq!(public, key.public());
        let (signed, signature) = token.rsplit_once('.').ok_or("no signature")?;
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, BASE64.decode(public)?)
            .verify(signed.as_bytes(), &BASE64.decode(signature)?)?;
        let (_, claims) = signed.split_once('.').ok_or("no claims")?;
        let claims: serde_json::Value = serde_json::from_slice(&BASE64.decode(claims)?)?;
        assert_eq!(claims["aud"], "https://push.example.com:8443");
        assert_eq!(claims["exp"], 43200);
        assert_eq!(claims["sub"], "mailto:a@example.com");
        Ok(())
    }

    #[test]
    fn refuses_pairs_that_do_not_match() -> Result<(), BoxError> {
        let private = VapidKey::generate()?;
        let public = VapidKey::from_bytes(&private)?.public;
        let private = BASE64.encode(private);
        assert!(VapidKey::parse(&format!("{public}="), &format!("{private}=")).is_ok());
        let other = VapidKey::from_bytes(&VapidKey::generate()?)?.public;
        for (public, private) in [
            (other.as_str(), private.as_str()),
            (&public, "AA"),
            (&public, "?"),
        ] {
            assert!(VapidKey::parse(public, private).is_err());
        }
        Ok(())
    }
}
