use std::time::Duration;

use async_trait::async_trait;
use fairshare_mcp::{Transport, TransportError};
use http::header::LOCATION;
use http::{Request, Response};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};

/// No tool uploads anything, so a call that takes longer is stuck, not busy.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The largest answer read from the server.
const MAX_BODY: usize = 8 << 20;

/// Calls the server over the network.
pub struct Https {
    client: Client,
    base: String,
}

impl Https {
    pub fn new(base: Url) -> Result<Self, reqwest::Error> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let client = Client::builder()
            .user_agent("fairshare-mcp")
            .timeout(TIMEOUT)
            // Following a redirect can turn a POST or DELETE into a GET, whose answer would read
            // as if the change had been made.
            .redirect(Policy::none())
            .build()?;
        Ok(Self {
            client,
            base: base.as_str().trim_end_matches('/').to_owned(),
        })
    }
}

#[async_trait]
impl Transport for Https {
    async fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, TransportError> {
        let (parts, body) = request.into_parts();
        let mut answer = self
            .client
            .request(parts.method, format!("{}{}", self.base, parts.uri))
            .headers(parts.headers)
            .body(body)
            .send()
            .await
            .map_err(TransportError::unreachable)?;
        let status = answer.status();
        if status.is_redirection() {
            let target = answer.headers().get(LOCATION);
            let target = target.and_then(|value| value.to_str().ok());
            let message = format!(
                "The server redirected this request to {:?} and nothing was changed. Set \
                 FAIRSHARE_URL to the address the server uses.",
                target.unwrap_or_default()
            );
            return Err(TransportError::new(message, "redirected"));
        }
        let mut body = Vec::new();
        while let Some(chunk) = answer.chunk().await.map_err(TransportError::unreachable)? {
            if body.len() + chunk.len() > MAX_BODY {
                return Err(TransportError::new(
                    "The server sent an answer too large to read. Ask for fewer results.",
                    "more than 8 MB",
                ));
            }
            body.extend_from_slice(&chunk);
        }
        let mut response = Response::new(body);
        *response.status_mut() = status;
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    fn me(method: &str) -> Request<Vec<u8>> {
        let request = Request::builder().method(method).uri("/api/v1/me");
        let request = request.header("authorization", "Bearer token");
        request.body(Vec::new()).expect("request")
    }

    /// Answers one request with `answer` and returns what it got.
    async fn once(answer: &'static str) -> (Url, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let address = listener.local_addr().expect("address");
        let served = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("connection");
            let mut buffer = vec![0; 4096];
            let count = stream.read(&mut buffer).await.expect("request");
            stream.write_all(answer.as_bytes()).await.expect("answer");
            String::from_utf8_lossy(&buffer[..count]).into_owned()
        });
        let url = format!("http://{address}/split/").parse().expect("url");
        (url, served)
    }

    #[tokio::test]
    async fn sends_requests_below_the_address() {
        let (url, served) =
            once("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}").await;
        let answer = Https::new(url).expect("client").send(me("GET")).await;
        assert_eq!(answer.expect("answer").body(), b"{}");
        let request = served.await.expect("served");
        assert!(request.starts_with("GET /split/api/v1/me HTTP/1.1"));
        assert!(request.contains("authorization: Bearer token"));
    }

    #[tokio::test]
    async fn refuses_redirects() {
        let (url, _) = once(
            "HTTP/1.1 302 Found\r\nlocation: /moved\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        )
        .await;
        let answer = Https::new(url).expect("client").send(me("DELETE")).await;
        let error = answer.expect_err("refused").to_string();
        assert!(error.contains("/moved"), "{error}");
        assert!(error.contains("nothing was changed"), "{error}");
    }

    #[tokio::test]
    async fn keeps_addresses_out_of_messages() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let address = listener.local_addr().expect("address");
        drop(listener);
        let url = format!("http://{address}").parse().expect("url");
        let answer = Https::new(url).expect("client").send(me("GET")).await;
        let error = answer.expect_err("refused");
        assert!(!error.to_string().contains("127.0.0.1"), "{error}");
        assert!(error.source().is_some());
    }
}
