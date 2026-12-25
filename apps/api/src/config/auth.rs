//! RSAuth's variables. RSAuth parses the `AUTH_*` values itself; this fills in what Fairshare
//! already knows and refuses what would go around it.

use std::collections::HashMap;

use fairshare_core::Environment;
use fairshare_database::{Env, EnvParser};
use url::Url;

/// The secrets committed in `.env.sample`, which only `local` and `development` accept.
const SAMPLES: [(&str, &str); 3] = [
    (
        "AUTH_ENCRYPTION_KEY",
        "vkhHh_Dasa0jJke_3BRjzNYkFvaJCAHeKFi_50a2nzY",
    ),
    (
        "AUTH_EMAIL_SECRET",
        "8d6d28371538e140cc6d3ccf38244dddb87e639ebdf60bf9b57fe2c7dd5ed87e",
    ),
    ("AUTH_SETUP_TOKEN", "local-setup-7c92ee33caaf7f55"),
];

/// Who may join is `SIGNUP_MODE`'s decision, so RSAuth never opens an account by itself.
const NEW_ACCOUNTS: [&str; 3] = [
    "AUTH_EMAIL_NEW_ACCOUNTS",
    "AUTH_REGISTRATION",
    "AUTH_OIDC_NEW_ACCOUNTS",
];

/// Refuses the sample's secrets and the development mail switches where people sign in for real,
/// and any setting that lets accounts in past `SIGNUP_MODE`.
pub fn check(parser: &mut EnvParser<'_>, environment: Environment) {
    for name in NEW_ACCOUNTS {
        let value = parser
            .optional(name)
            .map(|value| value.to_ascii_lowercase());
        if matches!(value.as_deref(), Some("open" | "active")) {
            parser.reject(name);
        }
    }
    if matches!(environment, Environment::Staging | Environment::Production) {
        for (name, sample) in SAMPLES {
            // RSAuth also reads padded base64url, so padding does not make it another value.
            if parser
                .optional(name)
                .is_some_and(|value| value.trim_end_matches('=') == sample)
            {
                parser.reject(name);
            }
        }
    }
    if !environment.is_local() {
        for name in ["AUTH_SMTP_LOG", "AUTH_SMTP_ALLOW_PLAIN"] {
            if parser.flag(name, false) {
                parser.reject(name);
            }
        }
    }
}

/// The environment as RSAuth gets it, with Fairshare's defaults: sign-in by email, new accounts
/// that wait until `SIGNUP_MODE` lets them in, access tokens for the MCP server, the key vaults of
/// encrypted accounts, and the server's address. RSAuth refuses settings of a method that is off,
/// so those are only filled in while it is on.
pub fn auth_vars(env: &Env, app_name: &str, base_url: &Url) -> HashMap<String, String> {
    let link = format!("{}/sign-in", base_url.as_str().trim_end_matches('/'));
    let origin = base_url.origin().ascii_serialization();
    let methods = env.get("AUTH_METHODS").unwrap_or("email");
    let enabled = |method: &str| {
        let mut names = methods.split(',').map(str::trim);
        names.any(|name| name.eq_ignore_ascii_case(method))
    };
    let mut defaults = vec![
        ("AUTH_METHODS", methods),
        ("AUTH_PUBLIC_URL", &*origin),
        ("AUTH_ACCESS_TOKENS", "true"),
        ("AUTH_VAULT", "true"),
    ];
    if enabled("email") {
        defaults.push(("AUTH_PRODUCT_NAME", app_name));
        defaults.push(("AUTH_EMAIL_NEW_ACCOUNTS", "pending"));
        defaults.push(("AUTH_EMAIL_LINK_URL", &*link));
    }
    if enabled("password") {
        defaults.push(("AUTH_REGISTRATION", "pending"));
    }
    if enabled("oidc") {
        defaults.push(("AUTH_OIDC_NEW_ACCOUNTS", "pending"));
    }
    let mut vars = env.vars().clone();
    for (name, value) in defaults {
        if env.get(name).is_none() {
            vars.insert(name.to_owned(), value.to_owned());
        }
    }
    vars
}

#[cfg(test)]
mod tests {
    use rsauth::AuthConfig;
    use rsauth::smtp::SmtpConfig;

    use super::*;

    const SAMPLE: &str = include_str!("../../.env.sample");

    fn sample() -> Env {
        SAMPLE
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect()
    }

    #[test]
    fn the_sample_starts_a_local_server() {
        let env = sample();
        let config = crate::AppConfig::parse(&env).expect("valid");
        let vars = auth_vars(&env, &config.app_name, &config.base_url);
        assert!(AuthConfig::parse(&vars).is_ok());
        assert!(SmtpConfig::parse(&vars).expect("valid").is_some());
        for (name, value) in SAMPLES {
            assert_eq!(env.get(name), Some(value), "{name}");
        }
    }

    #[test]
    fn keeps_what_the_operator_set() {
        let env = Env::from([
            ("AUTH_EMAIL_LINK_URL", "https://app.example.com/in"),
            ("AUTH_PRODUCT_NAME", " "),
        ]);
        let base = Url::parse("https://split.example.com/money/").expect("url");
        let vars = auth_vars(&env, "Fairshare", &base);
        assert_eq!(vars["AUTH_EMAIL_LINK_URL"], "https://app.example.com/in");
        assert_eq!(vars["AUTH_PRODUCT_NAME"], "Fairshare");
        assert_eq!(vars["AUTH_PUBLIC_URL"], "https://split.example.com");
    }

    #[cfg(feature = "oidc")]
    #[test]
    fn leaves_out_the_settings_of_methods_that_are_off() {
        let env = Env::from([
            ("AUTH_METHODS", "oidc"),
            ("AUTH_ENCRYPTION_KEY", SAMPLES[0].1),
            ("AUTH_OIDC_ISSUER", "https://id.example.com"),
            ("AUTH_OIDC_CLIENT_ID", "fairshare"),
        ]);
        let base = Url::parse("https://split.example.com").expect("url");
        let vars = auth_vars(&env, "Fairshare", &base);
        assert_eq!(vars["AUTH_OIDC_NEW_ACCOUNTS"], "pending");
        assert!(AuthConfig::parse(&vars).is_ok());
    }

    fn refused(pairs: &[(&str, &str)], environment: Environment) -> Vec<&'static str> {
        let env: Env = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let mut parser = EnvParser::new(&env);
        check(&mut parser, environment);
        parser.finish("test").err().map_or(Vec::new(), |e| e.fields)
    }

    #[test]
    fn refuses_sample_secrets_where_people_sign_in() {
        let names: Vec<&str> = SAMPLES.iter().map(|(name, _)| *name).collect();
        assert_eq!(refused(&SAMPLES, Environment::Production), names);
        assert_eq!(refused(&SAMPLES, Environment::Staging), names);
        assert!(refused(&SAMPLES, Environment::Local).is_empty());
        let padded = format!("{}=", SAMPLES[0].1);
        assert_eq!(
            refused(&[(SAMPLES[0].0, &padded)], Environment::Production),
            [SAMPLES[0].0]
        );
    }

    #[test]
    fn refuses_accounts_that_skip_the_signup_mode() {
        assert_eq!(
            refused(
                &[
                    ("AUTH_EMAIL_NEW_ACCOUNTS", "Open"),
                    ("AUTH_REGISTRATION", "off"),
                    ("AUTH_OIDC_NEW_ACCOUNTS", "active"),
                ],
                Environment::Local
            ),
            ["AUTH_EMAIL_NEW_ACCOUNTS", "AUTH_OIDC_NEW_ACCOUNTS"]
        );
    }

    #[test]
    fn keeps_development_mail_switches_local() {
        let pairs = [("AUTH_SMTP_LOG", "true"), ("AUTH_SMTP_ALLOW_PLAIN", "1")];
        assert!(refused(&pairs, Environment::Local).is_empty());
        assert_eq!(
            refused(&pairs, Environment::Development),
            ["AUTH_SMTP_LOG", "AUTH_SMTP_ALLOW_PLAIN"]
        );
    }
}
