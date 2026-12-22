//! The optional parts of the server: receipt storage, AI, push and email.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use fairshare_core::Environment;
use fairshare_database::EnvParser;
use fairshare_notifications::VapidKey;
use fairshare_providers::Effort;
use fairshare_storage::S3Config;
use url::Url;

/// A value that never shows up in logs.
#[derive(Clone, Eq, PartialEq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret([redacted])")
    }
}

/// Where receipt images are kept (`BLOB_STORE`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BlobConfig {
    /// The folder `DATA_DIR`.
    Local(PathBuf),
    /// The application's own database.
    Postgres,
    /// An S3-compatible bucket.
    S3(Box<S3Config>),
}

impl BlobConfig {
    pub fn parse(parser: &mut EnvParser<'_>) -> Self {
        let store = parser.optional("BLOB_STORE").unwrap_or_default();
        match store.to_ascii_lowercase().as_str() {
            "" | "local" => Self::Local(
                parser
                    .optional("DATA_DIR")
                    .unwrap_or("data".to_owned())
                    .into(),
            ),
            "postgres" => Self::Postgres,
            "s3" => Self::S3(Box::new(S3Config {
                bucket: parser.required("S3_BUCKET"),
                region: either(parser, "S3_REGION", "AWS_REGION"),
                endpoint: web_url(parser, "S3_ENDPOINT"),
                access_key: either(parser, "S3_ACCESS_KEY_ID", "AWS_ACCESS_KEY_ID"),
                secret_key: either(parser, "S3_SECRET_ACCESS_KEY", "AWS_SECRET_ACCESS_KEY"),
                session_token: parser.optional("AWS_SESSION_TOKEN"),
                prefix: parser.optional("S3_PREFIX").unwrap_or_default(),
            })),
            _ => {
                parser.reject("BLOB_STORE");
                Self::Postgres
            }
        }
    }
}

/// `name`, or the variable AWS's own tools use.
fn either(parser: &mut EnvParser<'_>, name: &'static str, aws: &'static str) -> String {
    match parser.optional(name).or_else(|| parser.optional(aws)) {
        Some(value) => value,
        None => {
            parser.reject(name);
            String::new()
        }
    }
}

/// An absolute `http://` or `https://` URL.
pub fn web_url(parser: &mut EnvParser<'_>, name: &'static str) -> Option<Url> {
    let url = parser.optional_parse::<Url>(name)?;
    if matches!(url.scheme(), "http" | "https") && url.has_host() {
        return Some(url);
    }
    parser.reject(name);
    None
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiProvider {
    Anthropic,
    /// Any server with an OpenAI-compatible chat API, such as Ollama.
    OpenAi,
}

/// Who reads receipts and drafts expenses (`AI_*`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AiConfig {
    pub provider: AiProvider,
    pub key: Option<Secret>,
    pub base_url: Option<Url>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    /// Where exchange rates for drafts in another currency come from.
    pub rates_url: Option<Url>,
}

const RATES_URL: &str = "https://open.er-api.com/v6/latest/USD";

impl AiConfig {
    /// `None` while AI is off, the default.
    pub fn parse(parser: &mut EnvParser<'_>) -> Option<Self> {
        let name = parser.optional("AI_PROVIDER").unwrap_or_default();
        let provider = match name.to_ascii_lowercase().as_str() {
            "" | "none" => None,
            "anthropic" => Some(AiProvider::Anthropic),
            "openai" => Some(AiProvider::OpenAi),
            _ => {
                parser.reject("AI_PROVIDER");
                None
            }
        };
        let config = Self {
            provider: provider.unwrap_or(AiProvider::Anthropic),
            key: parser.optional("AI_API_KEY").map(Secret),
            base_url: web_url(parser, "AI_BASE_URL"),
            model: parser.optional("AI_MODEL"),
            effort: parser.optional_parse("AI_EFFORT"),
            rates_url: match parser.optional("RATES_URL").as_deref() {
                Some("none") => None,
                Some(_) => web_url(parser, "RATES_URL"),
                None => Url::parse(RATES_URL).ok(),
            },
        };
        match provider? {
            AiProvider::Anthropic => {
                if config.key.is_none() {
                    parser.reject("AI_API_KEY");
                }
            }
            AiProvider::OpenAi => {
                if config.base_url.is_none() {
                    parser.reject("AI_BASE_URL");
                }
                if config.model.is_none() {
                    parser.reject("AI_MODEL");
                }
            }
        }
        Some(config)
    }
}

/// Web Push (`VAPID_*`, `PUSH_ALLOW_PRIVATE`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PushConfig {
    /// The operator's key pair, public then private. Without one, the database keeps a generated
    /// key.
    pub keys: Option<(String, Secret)>,
    /// Whom push services contact about this server.
    pub subject: String,
    /// Lets devices register push services on private addresses, for a UnifiedPush server on the
    /// home network.
    pub allow_private: bool,
}

impl PushConfig {
    pub fn parse(parser: &mut EnvParser<'_>, base_url: &Url, sender: Option<&str>) -> Self {
        let keys = match (
            parser.optional("VAPID_PUBLIC_KEY"),
            parser.optional("VAPID_PRIVATE_KEY"),
        ) {
            (Some(public), Some(private)) => {
                if VapidKey::parse(&public, &private).is_err() {
                    parser.reject("VAPID_PRIVATE_KEY");
                }
                Some((public, Secret(private)))
            }
            (None, None) => None,
            (None, Some(_)) => {
                parser.reject("VAPID_PUBLIC_KEY");
                None
            }
            (Some(_), None) => {
                parser.reject("VAPID_PRIVATE_KEY");
                None
            }
        };
        let subject = parser
            .optional("VAPID_SUBJECT")
            .unwrap_or_else(|| contact(base_url, sender));
        if !subject.starts_with("mailto:") && !subject.starts_with("https://") {
            parser.reject("VAPID_SUBJECT");
        }
        Self {
            keys,
            subject,
            allow_private: parser.flag("PUSH_ALLOW_PRIVATE", false),
        }
    }
}

/// The public address, else the address emails come from, else one at the server's host.
fn contact(base_url: &Url, sender: Option<&str>) -> String {
    if base_url.scheme() == "https" {
        return base_url.as_str().trim_end_matches('/').to_owned();
    }
    let address = sender.map(|from| match from.rsplit_once('<') {
        Some((_, address)) => address.trim_end().trim_end_matches('>'),
        None => from,
    });
    match address {
        Some(address) => format!("mailto:{address}"),
        None => format!(
            "mailto:admin@{}",
            base_url.host_str().unwrap_or("localhost")
        ),
    }
}

/// How notification emails go out. RSAuth reads the same `AUTH_SMTP_*` variables for sign-in
/// codes and checks them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailConfig {
    /// The SMTP server, or `None` to log emails instead of sending them (`local` only).
    pub url: Option<Secret>,
    pub timeout: Duration,
}

impl MailConfig {
    /// `None` without a mail server: notifications then only go out by push.
    pub fn parse(parser: &mut EnvParser<'_>, environment: Environment) -> Option<Self> {
        let url = parser.optional("AUTH_SMTP_URL").map(Secret);
        let logs = environment.is_local() && parser.flag("AUTH_SMTP_LOG", false);
        (url.is_some() || logs).then(|| Self {
            url: url.filter(|_| !logs),
            timeout: Duration::from_secs(parser.parse_or("AUTH_SMTP_TIMEOUT_SECONDS", 10)),
        })
    }
}
