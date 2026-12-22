use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use fairshare_core::domains::push::{Device, PushSender, SendError, is_blocked};
use fairshare_core::{BoxError, DomainError, DomainResult};
use jiff::Timestamp;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{AUTHORIZATION, CONTENT_ENCODING};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode};
use url::{Host, Url};

use crate::encryption::encrypt;
use crate::vapid::VapidKey;

/// How long push services keep a message for a device that is offline.
const TTL_SECONDS: &str = "86400";
/// People choose the push service, so a slow one is given up on soon.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Sends Web Push messages.
pub struct WebPush {
    client: Client,
    key: VapidKey,
    subject: String,
    allow_private: bool,
}

#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error("the address of the push service is not allowed")]
    Blocked,
    #[error("the push service answered with status {0}")]
    Status(u16),
}

impl WebPush {
    /// `subject` is a `mailto:` or `https:` address where a push service can reach the host.
    /// `allow_private` permits push services on the local network.
    ///
    /// Messages go straight to the push service, never through a proxy: a proxy would look up the
    /// address itself, past the check of where it leads.
    pub fn new(key: VapidKey, subject: String, allow_private: bool) -> DomainResult<Self> {
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(TIMEOUT)
            .dns_resolver(Arc::new(Guard { allow_private }))
            .build()
            .map_err(|error| DomainError::internal("notifications.push.client.failed", error))?;
        Ok(Self {
            client,
            key,
            subject,
            allow_private,
        })
    }

    async fn post(&self, endpoint: Url, body: Vec<u8>) -> Result<(), SendError> {
        let failed = |error: BoxError| SendError::Failed(error);
        // The client looks up names with `Guard`, but takes an address in the URL as it is.
        let address: Option<IpAddr> = match endpoint.host() {
            Some(Host::Ipv4(address)) => Some(address.into()),
            Some(Host::Ipv6(address)) => Some(address.into()),
            _ => None,
        };
        if address.is_some_and(|address| is_blocked(address, self.allow_private)) {
            return Err(failed(Failure::Blocked.into()));
        }
        let authorization = self
            .key
            .authorization(&endpoint, &self.subject, Timestamp::now())
            .map_err(|error| failed(error.into()))?;
        let request = self
            .client
            .post(endpoint)
            .header(AUTHORIZATION, authorization)
            .header(CONTENT_ENCODING, "aes128gcm")
            .header("TTL", TTL_SECONDS)
            .header("Urgency", "normal")
            .body(body);
        // The address is a secret of the device, so it stays out of errors.
        let response = request.send().await;
        let response = response.map_err(|error| failed(error.without_url().into()))?;
        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::GONE => Err(SendError::Gone),
            status if status.is_success() => Ok(()),
            status => Err(failed(Failure::Status(status.as_u16()).into())),
        }
    }
}

#[async_trait]
impl PushSender for WebPush {
    async fn send(&self, device: &Device, payload: &[u8]) -> Result<(), SendError> {
        let endpoint = Url::parse(&device.endpoint).map_err(|e| SendError::Failed(e.into()))?;
        let body = encrypt(payload, &device.key, &device.secret)
            .map_err(|error| SendError::Failed(error.into()))?
            .ok_or(SendError::TooLarge)?;
        self.post(endpoint, body).await
    }

    fn public_key(&self) -> &str {
        self.key.public()
    }
}

/// Looks up names, and leaves out addresses that messages may not go to. The client connects to
/// what this returns, so a name cannot lead elsewhere after the check.
struct Guard {
    allow_private: bool,
}

impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        let allow_private = self.allow_private;
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let allowed: Vec<SocketAddr> = found
                .filter(|address| !is_blocked(address.ip(), allow_private))
                .collect();
            if allowed.is_empty() {
                return Err(Failure::Blocked.into());
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Bytes;
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::routing::post;

    use super::*;

    async fn service() -> Result<Url, BoxError> {
        let accept = |headers: HeaderMap, body: Bytes| async move {
            let sent = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
            let ok = sent("ttl") == Some("86400")
                && sent("urgency") == Some("normal")
                && sent("content-encoding") == Some("aes128gcm")
                && sent("authorization").is_some_and(|value| value.starts_with("vapid t="))
                && body == "sealed";
            if ok {
                StatusCode::CREATED
            } else {
                StatusCode::BAD_REQUEST
            }
        };
        let app = Router::new()
            .route("/ok", post(accept))
            .route("/gone", post(|| async { StatusCode::GONE }))
            .route("/busy", post(|| async { StatusCode::TOO_MANY_REQUESTS }))
            .route(
                "/moved",
                post(|| async { (StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, "/ok")]) }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = Url::parse(&format!("http://{}", listener.local_addr()?))?;
        tokio::spawn(async move { axum::serve(listener, app).await });
        Ok(base)
    }

    fn sender(allow_private: bool) -> Result<WebPush, BoxError> {
        // Another test may have installed it already.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let key = VapidKey::from_bytes(&VapidKey::generate()?)?;
        Ok(WebPush::new(
            key,
            "mailto:a@example.com".to_owned(),
            allow_private,
        )?)
    }

    fn outcome(result: Result<(), SendError>) -> String {
        match result {
            Ok(()) => "sent".to_owned(),
            Err(SendError::Failed(error)) => {
                let mut text = error.to_string();
                let mut source = error.source();
                while let Some(inner) = source {
                    text = format!("{text}: {inner}");
                    source = inner.source();
                }
                text
            }
            Err(error) => error.to_string(),
        }
    }

    #[tokio::test]
    async fn reports_what_the_service_answers() -> Result<(), BoxError> {
        let (base, sender) = (service().await?, sender(true)?);
        for (path, expected) in [
            ("ok", "sent"),
            ("gone", "the push service no longer knows this device"),
            ("busy", "the push service answered with status 429"),
            ("moved", "the push service answered with status 307"),
        ] {
            let sent = sender.post(base.join(path)?, b"sealed".to_vec()).await;
            assert_eq!(outcome(sent), expected);
        }
        Ok(())
    }

    #[tokio::test]
    async fn stays_off_the_local_network() -> Result<(), BoxError> {
        let (base, sender) = (service().await?, sender(false)?);
        let port = base.port().unwrap_or_default();
        for host in ["127.0.0.1", "localhost", "[::1]"] {
            let url = Url::parse(&format!("http://{host}:{port}/ok"))?;
            let sent = outcome(sender.post(url, b"sealed".to_vec()).await);
            assert!(sent.contains("is not allowed"), "{host}: {sent}");
        }
        Ok(())
    }
}
