use url::{Host, Url};

/// Where the server is, and the token to use there.
pub struct Config {
    pub url: Url,
    pub token: String,
}

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum ConfigError {
    #[error(
        "mcp.config.env.missing: set FAIRSHARE_URL and FAIRSHARE_TOKEN (create a token in Fairshare, under Account)"
    )]
    Missing,
    #[error("mcp.config.url.invalid: FAIRSHARE_URL {0}")]
    Url(&'static str),
}

impl Config {
    pub fn load() -> Result<Self, ConfigError> {
        let read = |name| std::env::var(name).unwrap_or_default().trim().to_owned();
        let (url, token) = (read("FAIRSHARE_URL"), read("FAIRSHARE_TOKEN"));
        if url.is_empty() || token.is_empty() {
            return Err(ConfigError::Missing);
        }
        let url = server(&url)?;
        Ok(Self { url, token })
    }

    /// Whether the token crosses a network unencrypted.
    pub fn is_exposed(&self) -> bool {
        let is_local = match self.url.host() {
            Some(Host::Domain(name)) => name == "localhost",
            Some(Host::Ipv4(address)) => address.is_loopback(),
            Some(Host::Ipv6(address)) => address.is_loopback(),
            None => false,
        };
        self.url.scheme() == "http" && !is_local
    }
}

/// The server's address. A path is kept for servers behind a proxy that puts them under one.
fn server(text: &str) -> Result<Url, ConfigError> {
    let url = Url::parse(text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        .ok_or(ConfigError::Url(
            "is not a server address such as https://split.example.com",
        ))?;
    let has_user = !url.username().is_empty() || url.password().is_some();
    if has_user || url.query().is_some() || url.fragment().is_some() {
        return Err(ConfigError::Url(
            "must not contain a user name, password, query or fragment",
        ));
    }
    if url.path().trim_end_matches('/').ends_with("/api/v1") {
        return Err(ConfigError::Url(
            "ends in /api/v1; give the server's address without it",
        ));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_address() {
        for (text, is_exposed) in [
            ("https://split.example.com", false),
            ("https://example.com/split/", false),
            ("http://localhost:3000", false),
            ("http://127.0.0.1:3000", false),
            ("http://[::1]:3000", false),
            ("http://split.example.com", true),
            ("http://192.168.1.20:3000", true),
        ] {
            let url = server(text).expect(text);
            let token = String::new();
            assert_eq!(Config { url, token }.is_exposed(), is_exposed, "{text}");
        }
        for text in [
            "",
            "split.example.com",
            "split.example.com:3000",
            "ftp://split.example.com",
            "https://",
            "https://split.example.com/api/v1",
            "https://example.com/split/api/v1/",
            "https://user:pw@split.example.com",
            "https://split.example.com?x=1",
            "https://split.example.com/#top",
        ] {
            assert!(server(text).is_err(), "{text}");
        }
    }
}
