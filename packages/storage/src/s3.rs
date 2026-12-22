use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use fairshare_core::ports::blobs::BlobStore;
use fairshare_core::{DomainError, DomainResult};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Response, StatusCode};
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use url::Url;

const TIMEOUT: Duration = Duration::from_secs(30);
/// How long a signed request is valid.
const SIGNED: Duration = Duration::from_secs(60);

/// A bucket on AWS S3, MinIO, Cloudflare R2, Backblaze B2, or another S3-compatible service.
#[derive(Clone, Eq, PartialEq)]
pub struct S3Config {
    pub bucket: String,
    pub region: String,
    /// `None` for AWS. The scheme decides whether requests use TLS.
    pub endpoint: Option<Url>,
    pub access_key: String,
    pub secret_key: String,
    /// For temporary credentials.
    pub session_token: Option<String>,
    /// Put in front of every object's name, for a shared bucket.
    pub prefix: String,
}

/// Leaves the secrets out, so a logged configuration never carries them.
impl fmt::Debug for S3Config {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("S3Config")
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("endpoint", &self.endpoint)
            .field("access_key", &self.access_key)
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}

/// Objects stay private: the API hands them out to those who may see them.
pub struct S3Blobs {
    client: Client,
    bucket: Bucket,
    credentials: Credentials,
    prefix: String,
}

#[derive(Debug, thiserror::Error)]
#[error("status {0}")]
struct Refused(u16);

impl S3Blobs {
    pub fn new(config: S3Config) -> DomainResult<Self> {
        let invalid = |error: Box<dyn std::error::Error + Send + Sync>| {
            DomainError::internal("storage.s3.config.invalid", error)
        };
        // AWS wants the bucket in the host name. Other services all know it in the path, and
        // often have no certificate for the longer name.
        let (endpoint, style) = match config.endpoint {
            Some(endpoint) => (endpoint, UrlStyle::Path),
            None => {
                let endpoint = format!("https://s3.{}.amazonaws.com", config.region);
                let endpoint = endpoint
                    .parse()
                    .map_err(|e: url::ParseError| invalid(e.into()))?;
                (endpoint, UrlStyle::VirtualHost)
            }
        };
        let bucket = Bucket::new(endpoint, style, config.bucket, config.region)
            .map_err(|error| invalid(error.into()))?;
        let credentials = match config.session_token {
            Some(token) => Credentials::new_with_token(config.access_key, config.secret_key, token),
            None => Credentials::new(config.access_key, config.secret_key),
        };
        let client = Client::builder()
            .timeout(TIMEOUT)
            .build()
            .map_err(|error| invalid(error.into()))?;
        let prefix = match config.prefix.trim_matches('/') {
            "" => String::new(),
            prefix => format!("{prefix}/"),
        };
        Ok(Self {
            client,
            bucket,
            credentials,
            prefix,
        })
    }

    fn object(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }
}

/// The answer to a request, or `None` when there is no such object. The URL carries a signature, so it stays out of
/// errors.
async fn answer(request: reqwest::RequestBuilder, key: &str) -> DomainResult<Option<Response>> {
    let response = request.send().await;
    let response = response.map_err(|error| DomainError::internal(key, error.without_url()))?;
    match response.status() {
        StatusCode::NOT_FOUND => Ok(None),
        status if status.is_success() => Ok(Some(response)),
        status => Err(DomainError::internal(key, Refused(status.as_u16()))),
    }
}

#[async_trait]
impl BlobStore for S3Blobs {
    async fn put(&self, key: &str, data: Vec<u8>, content_type: &str) -> DomainResult<()> {
        let object = self.object(key);
        let mut action = self.bucket.put_object(Some(&self.credentials), &object);
        action.headers_mut().insert("content-type", content_type);
        let request = self
            .client
            .put(action.sign(SIGNED))
            .header(CONTENT_TYPE, content_type)
            .body(data);
        let failed = "storage.s3.put.failed";
        match answer(request, failed).await? {
            Some(_) => Ok(()),
            None => Err(DomainError::internal(failed, "there is no such bucket")),
        }
    }

    async fn get(&self, key: &str) -> DomainResult<Option<Vec<u8>>> {
        let object = self.object(key);
        let action = self.bucket.get_object(Some(&self.credentials), &object);
        let failed = "storage.s3.get.failed";
        let request = self.client.get(action.sign(SIGNED));
        let Some(response) = answer(request, failed).await? else {
            return Ok(None);
        };
        let data = response.bytes().await;
        let data = data.map_err(|error| DomainError::internal(failed, error.without_url()))?;
        Ok(Some(data.to_vec()))
    }

    async fn delete(&self, key: &str) -> DomainResult<()> {
        let object = self.object(key);
        let action = self.bucket.delete_object(Some(&self.credentials), &object);
        let request = self.client.delete(action.sign(SIGNED));
        answer(request, "storage.s3.delete.failed").await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Bytes;
    use axum::extract::{Query, State};
    use axum::http::{HeaderMap, Method, Uri};
    use fairshare_core::BoxError;

    use super::*;

    type Objects = Arc<Mutex<HashMap<String, (String, Bytes)>>>;

    async fn serve(
        State(objects): State<Objects>,
        method: Method,
        uri: Uri,
        Query(query): Query<HashMap<String, String>>,
        headers: HeaderMap,
        body: Bytes,
    ) -> (StatusCode, Bytes) {
        let scoped =
            |key: &String| key.starts_with("key/") && key.ends_with("/eu-1/s3/aws4_request");
        if !query.contains_key("X-Amz-Signature")
            || !query.get("X-Amz-Credential").is_some_and(scoped)
        {
            return (StatusCode::FORBIDDEN, Bytes::new());
        }
        let name = uri.path().to_owned();
        let mut objects = objects.lock().unwrap_or_else(|e| e.into_inner());
        match method {
            Method::PUT => {
                let content_type = headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok());
                objects.insert(name, (content_type.unwrap_or_default().to_owned(), body));
                (StatusCode::OK, Bytes::new())
            }
            Method::DELETE => {
                objects.remove(&name);
                (StatusCode::NO_CONTENT, Bytes::new())
            }
            _ => match objects.get(&name) {
                Some((_, data)) => (StatusCode::OK, data.clone()),
                None => (StatusCode::NOT_FOUND, Bytes::new()),
            },
        }
    }

    #[tokio::test]
    async fn stores_signed_objects() -> Result<(), BoxError> {
        // Another test may have installed it already.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let objects = Objects::default();
        let app = Router::new()
            .fallback(serve)
            .with_state(Arc::clone(&objects));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = format!("http://{}", listener.local_addr()?).parse()?;
        tokio::spawn(async move { axum::serve(listener, app).await });
        let config = |access_key: &str, endpoint: Url| S3Config {
            bucket: "photos".to_owned(),
            region: "eu-1".to_owned(),
            endpoint: Some(endpoint),
            access_key: access_key.to_owned(),
            secret_key: "secret".to_owned(),
            session_token: None,
            prefix: "/home/".to_owned(),
        };
        let store = S3Blobs::new(config("key", Url::clone(&endpoint)))?;
        assert_eq!(store.get("a/b.jpg").await?, None);
        store
            .put("a/b.jpg", b"photo".to_vec(), "image/jpeg")
            .await?;
        assert_eq!(store.get("a/b.jpg").await?.as_deref(), Some(&b"photo"[..]));
        {
            let objects = objects.lock().unwrap_or_else(|e| e.into_inner());
            let stored = objects.get("/photos/home/a/b.jpg").map(|(kind, _)| kind);
            assert_eq!(stored.map(String::as_str), Some("image/jpeg"));
        }
        store.delete("a/b.jpg").await?;
        store.delete("a/b.jpg").await?;
        assert_eq!(store.get("a/b.jpg").await?, None);

        let refused = S3Blobs::new(config("other", endpoint))?
            .get("a/b.jpg")
            .await;
        let error = refused.err().map(|error| format!("{error:?}"));
        assert!(error.is_some_and(|error| error.contains("403") && !error.contains("X-Amz")));
        Ok(())
    }
}
