use fairshare_core::{DomainError, DomainResult};
use reqwest::{Client, Response, StatusCode};

/// A status a service answered instead of a result.
#[derive(Debug, thiserror::Error)]
#[error("status {0}")]
pub(crate) struct Refused(pub(crate) u16);

/// An answer that is not what the service documents.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct Unusable(pub(crate) &'static str);

pub(crate) fn client() -> DomainResult<Client> {
    Client::builder()
        .user_agent("fairshare")
        .build()
        .map_err(|error| DomainError::internal("providers.http.client.failed", error))
}

pub(crate) fn refused(key: &str, status: StatusCode) -> DomainError {
    DomainError::internal(key, Refused(status.as_u16()))
}

/// Reads a body of at most `limit` bytes.
pub(crate) async fn body(mut response: Response, limit: usize, key: &str) -> DomainResult<Vec<u8>> {
    let mut body = Vec::new();
    let failed = |error: reqwest::Error| DomainError::internal(key, error.without_url());
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if body.len() + chunk.len() > limit {
            return Err(DomainError::internal(
                key,
                Unusable("the answer is too large"),
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
