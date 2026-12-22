use std::sync::Arc;

use async_trait::async_trait;
use fairshare_contracts::{DetailsResponse, ErrorResponse, ListResponse};
use http::header::{AUTHORIZATION, CONTENT_TYPE};
use http::{Method, Request, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;

const PREFIX: &str = "/api/v1";

/// Carries one request to the API. The address is only a path, such as `/api/v1/me`.
#[async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, TransportError>;
}

/// Why no usable answer came back. The assistant sees the message, only the log the cause, which
/// may name internal addresses.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct TransportError {
    message: String,
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
}

impl TransportError {
    pub fn new(
        message: impl Into<String>,
        source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
    ) -> Self {
        Self {
            message: message.into(),
            source: source.into(),
        }
    }

    pub fn unreachable(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::new(
            "The Fairshare server could not be reached. Try again in a moment.",
            source,
        )
    }

    fn unreadable(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::new("The Fairshare server sent an unexpected answer.", source)
    }
}

/// What a tool answers instead of its result.
#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    /// Something in the arguments the API never saw.
    #[error("{0}")]
    Invalid(String),
    #[error(
        "Not signed in. Create an access token in Fairshare, under Account, and set it as the bearer token."
    )]
    SignedOut,
    #[error("{}", describe(*.0, .1))]
    Refused(StatusCode, Box<ErrorResponse>),
    #[error(transparent)]
    Transport(#[from] TransportError),
}

fn describe(status: StatusCode, body: &ErrorResponse) -> String {
    let mut text = if body.error.is_empty() {
        format!("The request failed with status {}.", status.as_u16())
    } else {
        body.error.clone()
    };
    if let Some(field) = &body.field {
        text.push_str(&format!(" (field {field})"));
    }
    if let Some(id) = &body.request_id {
        text.push_str(&format!(" (request id {id})"));
    }
    text
}

/// The API as one caller sees it.
#[derive(Clone)]
pub struct Api {
    transport: Arc<dyn Transport>,
    token: String,
}

impl Api {
    pub fn new(transport: Arc<dyn Transport>, token: String) -> Self {
        Self { transport, token }
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ToolError> {
        let answer = self.call(Method::GET, path, Vec::new()).await?;
        Ok(read::<DetailsResponse<T>>(&answer)?.data)
    }

    pub async fn list<T: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<ListResponse<T>, ToolError> {
        read(&self.call(Method::GET, path, Vec::new()).await?)
    }

    pub async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, ToolError> {
        let body = serde_json::to_vec(body).map_err(TransportError::unreadable)?;
        let answer = self.call(Method::POST, path, body).await?;
        Ok(read::<DetailsResponse<T>>(&answer)?.data)
    }

    pub async fn delete(&self, path: &str) -> Result<(), ToolError> {
        self.call(Method::DELETE, path, Vec::new()).await.map(drop)
    }

    async fn call(&self, method: Method, path: &str, body: Vec<u8>) -> Result<Vec<u8>, ToolError> {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{PREFIX}{path}"))
            .header(AUTHORIZATION, format!("Bearer {}", self.token));
        if !body.is_empty() {
            request = request.header(CONTENT_TYPE, "application/json");
        }
        let request = request.body(body).map_err(TransportError::unreadable)?;
        let (parts, body) = self.transport.send(request).await?.into_parts();
        if parts.status.is_success() {
            return Ok(body);
        }
        if parts.status == StatusCode::UNAUTHORIZED {
            return Err(ToolError::SignedOut);
        }
        // A proxy in front of the server may answer something else than the API's envelope.
        let error = serde_json::from_slice(&body).unwrap_or(ErrorResponse {
            error: String::new(),
            code: None,
            field: None,
            details: None,
            request_id: None,
        });
        Err(ToolError::Refused(parts.status, Box::new(error)))
    }
}

fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T, ToolError> {
    serde_json::from_slice(body).map_err(|error| TransportError::unreadable(error).into())
}
