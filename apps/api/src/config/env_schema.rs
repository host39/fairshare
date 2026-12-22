//! API configuration parsed from environment variables. See `docs/env.md`.

use std::path::PathBuf;
use std::str::FromStr;

use fairshare_core::domains::signup::{Mode, Policy};
use fairshare_core::{Environment, LogLevel};
use fairshare_database::{DbConfig, Env, EnvError, EnvParser};
use fairshare_middleware::origin;
use url::Url;

use crate::config::auth;
use crate::config::options::{AiConfig, BlobConfig, MailConfig, PushConfig, web_url};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppConfig {
    pub environment: Environment,
    pub host: String,
    pub port: u16,
    pub log_level: LogLevel,
    pub auto_migrate: bool,
    /// Exact origins browsers may call the API from, besides localhost in `local`.
    pub cors_allowed_origins: Vec<String>,
    pub db: DbConfig,
    /// The name in emails, notifications and the apps.
    pub app_name: String,
    /// Where people reach the server, for the links in emails and invites.
    pub base_url: Url,
    /// Who may join until an administrator changes it in the app.
    pub signup: Policy,
    /// The compiled web app to serve next to the API.
    pub web_dir: Option<PathBuf>,
    pub blobs: BlobConfig,
    pub ai: Option<AiConfig>,
    /// AI requests per person and hour.
    pub ai_rate_limit: u32,
    pub push: PushConfig,
    pub mail: Option<MailConfig>,
    /// Whether people may show their Gravatar picture.
    pub gravatar: bool,
    /// Whether assistants may connect at `/mcp`.
    pub mcp: bool,
}

impl AppConfig {
    pub fn parse(env: &Env) -> Result<Self, EnvError> {
        let mut parser = EnvParser::new(env);
        let environment = parser.parse::<Environment>("ENVIRONMENT");
        let base_url = base_url(&mut parser, environment);
        let sender = parser.optional("AUTH_SMTP_FROM");
        auth::check(&mut parser, environment);
        let config = Self {
            environment,
            host: parser.optional("HOST").unwrap_or("127.0.0.1".to_owned()),
            port: parser.parse_or("PORT", 3000),
            log_level: parser.parse_or("LOG_LEVEL", LogLevel::Info),
            auto_migrate: parser.flag("AUTO_MIGRATE", true),
            cors_allowed_origins: origins(&mut parser),
            db: DbConfig::parse(env)?,
            app_name: parser
                .optional("APP_NAME")
                .unwrap_or("Fairshare".to_owned()),
            signup: signup(&mut parser),
            web_dir: parser.optional("WEB_DIR").map(PathBuf::from),
            blobs: BlobConfig::parse(&mut parser),
            ai: AiConfig::parse(&mut parser),
            ai_rate_limit: parser.parse_or("AI_RATE_LIMIT", 30),
            push: PushConfig::parse(&mut parser, &base_url, sender.as_deref()),
            mail: MailConfig::parse(&mut parser, environment),
            gravatar: parser.flag("GRAVATAR", true),
            mcp: parser.flag("MCP_ENABLED", true),
            base_url,
        };
        if config.port == 0 {
            parser.reject("PORT");
        }
        if config.ai_rate_limit == 0 {
            parser.reject("AI_RATE_LIMIT");
        }
        if config
            .web_dir
            .as_ref()
            .is_some_and(|dir| !dir.join("index.html").is_file())
        {
            parser.reject("WEB_DIR");
        }
        parser.finish("api.config.env.invalid")?;
        Ok(config)
    }

    /// The base URL without a slash at the end, as links use it.
    pub fn public_url(&self) -> &str {
        self.base_url.as_str().trim_end_matches('/')
    }
}

/// `BASE_URL`, which only `local` may leave out: a guessed address would send people's links and
/// sign-in codes to the wrong place.
fn base_url(parser: &mut EnvParser<'_>, environment: Environment) -> Url {
    let fallback = Url::from_str("http://localhost:3000").expect("a valid URL");
    if parser.optional("BASE_URL").is_none() {
        if !environment.is_local() {
            parser.reject("BASE_URL");
        }
        return fallback;
    }
    let Some(url) = web_url(parser, "BASE_URL") else {
        return fallback;
    };
    if url.query().is_some() || url.fragment().is_some() || !url.username().is_empty() {
        parser.reject("BASE_URL");
    }
    url
}

fn origins(parser: &mut EnvParser<'_>) -> Vec<String> {
    let entries = comma_list(parser, "CORS_ALLOWED_ORIGINS");
    let origins: Vec<String> = entries.iter().filter_map(|entry| origin(entry)).collect();
    // One bad entry refuses the whole list, so a typo never narrows or widens it unnoticed.
    if origins.len() != entries.len() {
        parser.reject("CORS_ALLOWED_ORIGINS");
    }
    origins
}

fn signup(parser: &mut EnvParser<'_>) -> Policy {
    let mode = parser.parse_or("SIGNUP_MODE", Mode::Invite);
    let domains = comma_list(parser, "SIGNUP_ALLOWED_DOMAINS");
    // The variable takes domains only. Single addresses are added in the app.
    if domains.iter().any(|domain| domain.contains('@')) {
        parser.reject("SIGNUP_ALLOWED_DOMAINS");
    }
    Policy::new(mode, domains.iter().map(String::as_str)).unwrap_or_else(|_| {
        parser.reject("SIGNUP_ALLOWED_DOMAINS");
        Policy::default()
    })
}

fn comma_list(parser: &EnvParser<'_>, name: &'static str) -> Vec<String> {
    parser
        .optional(name)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::config::{AiProvider, Secret};

    use super::*;

    const DB: [(&str, &str); 5] = [
        ("DB_HOST", "localhost"),
        ("DB_PORT", "5432"),
        ("DB_NAME", "fairshare"),
        ("DB_USER", "postgres"),
        ("DB_PASSWORD", "postgres"),
    ];

    fn parse(extra: &[(&str, &str)]) -> Result<AppConfig, EnvError> {
        let env = [("ENVIRONMENT", "local")]
            .iter()
            .chain(&DB)
            .chain(extra)
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        AppConfig::parse(&env)
    }

    fn refused(extra: &[(&str, &str)]) -> Vec<&'static str> {
        let error = parse(extra).expect_err("refused");
        assert_eq!(error.key, "api.config.env.invalid");
        error.fields
    }

    #[test]
    fn applies_defaults() {
        let config = parse(&[]).expect("valid");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 3000);
        assert_eq!(config.log_level, LogLevel::Info);
        assert!(config.auto_migrate && config.gravatar && config.mcp);
        assert!(config.cors_allowed_origins.is_empty());
        assert_eq!(config.public_url(), "http://localhost:3000");
        assert_eq!(config.signup.mode, Mode::Invite);
        assert_eq!(config.blobs, BlobConfig::Local("data".into()));
        assert_eq!(config.ai, None);
        assert_eq!(config.ai_rate_limit, 30);
        assert_eq!(config.mail, None);
        assert_eq!(config.push.subject, "mailto:admin@localhost");
    }

    #[test]
    fn reads_switches_strictly() {
        for (text, on) in [("Yes", true), ("on", true), ("1", true), ("off", false)] {
            let config = parse(&[("MCP_ENABLED", text), ("AUTO_MIGRATE", text)]).expect("valid");
            assert_eq!((config.mcp, config.auto_migrate), (on, on), "{text}");
        }
        assert_eq!(
            refused(&[
                ("AUTO_MIGRATE", "never"),
                ("PUSH_ALLOW_PRIVATE", "tru"),
                ("GRAVATAR", "2"),
                ("MCP_ENABLED", "enabled"),
            ]),
            [
                "AUTO_MIGRATE",
                "PUSH_ALLOW_PRIVATE",
                "GRAVATAR",
                "MCP_ENABLED"
            ]
        );
    }

    #[test]
    fn reports_every_invalid_value() {
        assert_eq!(
            refused(&[
                ("PORT", "http"),
                ("LOG_LEVEL", "loud"),
                ("SIGNUP_MODE", "anyone"),
                ("BLOB_STORE", "ftp"),
                ("AI_PROVIDER", "abacus"),
                ("AI_RATE_LIMIT", "0"),
                ("WEB_DIR", "/nowhere"),
            ]),
            [
                "PORT",
                "LOG_LEVEL",
                "SIGNUP_MODE",
                "BLOB_STORE",
                "AI_PROVIDER",
                "AI_RATE_LIMIT",
                "WEB_DIR",
            ]
        );
        assert_eq!(refused(&[("PORT", "0")]), ["PORT"]);
    }

    #[test]
    fn needs_a_public_address() {
        for value in [
            "split.example.com",
            "ftp://split.example.com",
            "https://split.example.com?a=b",
            "https://user@split.example.com",
        ] {
            assert_eq!(refused(&[("BASE_URL", value)]), ["BASE_URL"], "{value}");
        }
        assert_eq!(refused(&[("ENVIRONMENT", "production")]), ["BASE_URL"]);
        let config = parse(&[("BASE_URL", "https://split.example.com/")]).expect("valid");
        assert_eq!(config.public_url(), "https://split.example.com");
        assert_eq!(config.push.subject, "https://split.example.com");
    }

    #[test]
    fn reads_who_may_join() {
        let config = parse(&[
            ("SIGNUP_MODE", "approval"),
            ("SIGNUP_ALLOWED_DOMAINS", "example.com, Example.org"),
        ])
        .expect("valid");
        assert_eq!(config.signup.mode, Mode::Approval);
        assert_eq!(config.signup.allowed.len(), 2);
        for value in ["ana@example.com", "example", "exa mple.com"] {
            assert_eq!(
                refused(&[("SIGNUP_ALLOWED_DOMAINS", value)]),
                ["SIGNUP_ALLOWED_DOMAINS"],
                "{value}"
            );
        }
    }

    #[test]
    fn splits_cors_origins() {
        let read = |value| parse(&[("CORS_ALLOWED_ORIGINS", value)]);
        assert_eq!(
            read("https://app.example.com, tauri://localhost,")
                .expect("valid")
                .cors_allowed_origins,
            ["https://app.example.com", "tauri://localhost"]
        );
        assert_eq!(
            read("https://app.example.com,.example.org")
                .expect_err("refused")
                .fields,
            ["CORS_ALLOWED_ORIGINS"]
        );
    }

    #[test]
    fn needs_what_the_ai_provider_needs() {
        assert_eq!(refused(&[("AI_PROVIDER", "anthropic")]), ["AI_API_KEY"]);
        assert_eq!(
            refused(&[("AI_PROVIDER", "openai")]),
            ["AI_BASE_URL", "AI_MODEL"]
        );
        let ai = parse(&[
            ("AI_PROVIDER", "openai"),
            ("AI_BASE_URL", "http://ollama:11434/v1"),
            ("AI_MODEL", "llava"),
            ("RATES_URL", "none"),
        ])
        .expect("valid")
        .ai
        .expect("on");
        assert_eq!(ai.provider, AiProvider::OpenAi);
        assert_eq!(ai.rates_url, None);
    }

    #[test]
    fn reads_an_s3_bucket() {
        assert_eq!(
            refused(&[("BLOB_STORE", "s3"), ("S3_ENDPOINT", "minio:9000")]),
            [
                "S3_BUCKET",
                "S3_REGION",
                "S3_ENDPOINT",
                "S3_ACCESS_KEY_ID",
                "S3_SECRET_ACCESS_KEY"
            ]
        );
        let config = parse(&[
            ("BLOB_STORE", "s3"),
            ("S3_BUCKET", "receipts"),
            ("AWS_REGION", "eu-west-1"),
            ("AWS_ACCESS_KEY_ID", "id"),
            ("S3_SECRET_ACCESS_KEY", "hidden"),
        ])
        .expect("valid");
        assert!(matches!(&config.blobs, BlobConfig::S3(s3) if s3.region == "eu-west-1"));
        assert!(!format!("{config:?}").contains("hidden"));
    }

    #[test]
    fn takes_both_push_keys_or_none() {
        assert_eq!(
            refused(&[("VAPID_PUBLIC_KEY", "abc")]),
            ["VAPID_PRIVATE_KEY"]
        );
        assert_eq!(
            refused(&[("VAPID_PUBLIC_KEY", "abc"), ("VAPID_PRIVATE_KEY", "def")]),
            ["VAPID_PRIVATE_KEY"]
        );
        assert_eq!(
            refused(&[("VAPID_SUBJECT", "admin@example.com")]),
            ["VAPID_SUBJECT"]
        );
    }

    #[test]
    fn sends_mail_through_the_sign_in_server() {
        let config = parse(&[
            ("AUTH_SMTP_URL", "smtps://user:hidden@mail.example.com"),
            ("AUTH_SMTP_FROM", "Fairshare <money@example.com>"),
        ])
        .expect("valid");
        let mail = config.mail.expect("on");
        assert_eq!(
            mail.url.as_ref().map(Secret::expose),
            Some("smtps://user:hidden@mail.example.com")
        );
        assert_eq!(config.push.subject, "mailto:money@example.com");
        let logged = parse(&[("AUTH_SMTP_LOG", "true")]).expect("valid").mail;
        assert_eq!(logged.expect("on").url, None);
    }
}
