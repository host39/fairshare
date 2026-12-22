//! Domain errors.
//!
//! Services fail with a [`DomainError`] variant. Messages are human-readable English because API
//! clients see them. Machine identifiers go in `code`, `field`, and `context`.
//!
//! [`DomainError::Internal`] is the one exception: it carries a dotted operational key (for example
//! `database.widgets.insert.failed`) for logs, and clients only ever see a generic message.

use std::collections::BTreeMap;

use serde_json::Value;

/// Extra structured data attached to an error (`details` in the HTTP error body).
pub type Context = BTreeMap<String, Value>;

/// A boxed error from infrastructure code (database driver, network client, and so on).
pub type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

pub type DomainResult<T> = Result<T, DomainError>;

#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    /// A domain failure that fits no narrower variant. Maps to 400.
    #[error("{message}")]
    Domain {
        message: String,
        code: String,
        context: Context,
    },

    /// A requested entity does not exist, or the caller may not know that it does. Maps to 404.
    #[error("{entity_name} not found.")]
    EntityNotFound { entity_name: String },

    /// Input failed validation. Maps to 400.
    #[error("{message}")]
    Validation {
        message: String,
        field: Option<String>,
        context: Context,
    },

    /// The caller may not perform the operation. Maps to 403.
    #[error("{message}")]
    Forbidden { message: String, context: Context },

    /// A business rule or invariant was violated. Maps to 422.
    #[error("{message}")]
    BusinessRule {
        message: String,
        rule_code: String,
        context: Context,
    },

    /// The state of something stands in the way, such as a balance that is not settled. Maps
    /// to 409.
    #[error("{message}")]
    Conflict { message: String },

    /// The caller did something too often. Maps to 429.
    #[error("{message}")]
    RateLimited { message: String },

    /// A part of the server is not configured or not reachable. Maps to 503.
    #[error("{message}")]
    Unavailable { message: String, code: String },

    /// Infrastructure failure. Maps to 500. `key` is a dotted log key, never shown to clients.
    #[error("{key}")]
    Internal {
        key: String,
        #[source]
        source: Option<BoxError>,
    },
}

impl DomainError {
    pub fn new(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::Domain {
            message: message.into(),
            code: code.into(),
            context: Context::new(),
        }
    }

    pub fn not_found(entity_name: impl Into<String>) -> Self {
        Self::EntityNotFound {
            entity_name: entity_name.into(),
        }
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict {
            message: message.into(),
        }
    }

    /// An id the caller chose already names something they may not reuse it for. It reads the same
    /// whatever the id names, so it says nothing about whose it is.
    pub fn taken() -> Self {
        Self::conflict("That id is already in use. Try again with a new one.")
    }

    pub fn rate_limited(message: impl Into<String>) -> Self {
        Self::RateLimited {
            message: message.into(),
        }
    }

    pub fn unavailable(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::Unavailable {
            message: message.into(),
            code: code.into(),
        }
    }

    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::EntityNotFound { .. })
    }

    /// Refuses `field` of the request.
    pub fn invalid(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::validation(message).with_field(field)
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation {
            message: message.into(),
            field: None,
            context: Context::new(),
        }
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Forbidden {
            message: message.into(),
            context: Context::new(),
        }
    }

    pub fn business_rule(message: impl Into<String>, rule_code: impl Into<String>) -> Self {
        Self::BusinessRule {
            message: message.into(),
            rule_code: rule_code.into(),
            context: Context::new(),
        }
    }

    /// Wraps an infrastructure failure under a dotted log key.
    pub fn internal(key: impl Into<String>, source: impl Into<BoxError>) -> Self {
        Self::Internal {
            key: key.into(),
            source: Some(source.into()),
        }
    }

    /// Sets the failing field on a [`DomainError::Validation`]; other variants are unchanged.
    #[must_use]
    pub fn with_field(mut self, name: impl Into<String>) -> Self {
        if let Self::Validation { field, .. } = &mut self {
            *field = Some(name.into());
        }
        self
    }

    /// Adds a context entry. Variants without a context ignore this.
    #[must_use]
    pub fn with_context(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        match &mut self {
            Self::Domain { context, .. }
            | Self::Validation { context, .. }
            | Self::Forbidden { context, .. }
            | Self::BusinessRule { context, .. } => {
                context.insert(key.into(), value.into());
            }
            Self::EntityNotFound { .. }
            | Self::Conflict { .. }
            | Self::RateLimited { .. }
            | Self::Unavailable { .. }
            | Self::Internal { .. } => {}
        }
        self
    }

    /// Machine-readable error code for clients and log filters.
    pub fn code(&self) -> &str {
        match self {
            Self::Domain { code, .. } | Self::Unavailable { code, .. } => code,
            Self::EntityNotFound { .. } => "ENTITY_NOT_FOUND",
            Self::Validation { .. } => "VALIDATION_ERROR",
            Self::Forbidden { .. } => "FORBIDDEN",
            Self::BusinessRule { rule_code, .. } => rule_code,
            Self::Conflict { .. } => "CONFLICT",
            Self::RateLimited { .. } => "RATE_LIMITED",
            Self::Internal { .. } => "INTERNAL_ERROR",
        }
    }

    /// Structured details for the HTTP error body. Empty for internal errors.
    pub fn context(&self) -> Context {
        match self {
            Self::Domain { context, .. }
            | Self::Validation { context, .. }
            | Self::Forbidden { context, .. }
            | Self::BusinessRule { context, .. } => context.clone(),
            Self::EntityNotFound { entity_name } => {
                Context::from([("entityName".to_owned(), Value::from(entity_name.as_str()))])
            }
            Self::Conflict { .. }
            | Self::RateLimited { .. }
            | Self::Unavailable { .. }
            | Self::Internal { .. } => Context::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_the_error_code() {
        let error = DomainError::new("something failed", "DOMAIN_ERROR");
        assert_eq!(error.code(), "DOMAIN_ERROR");
        assert_eq!(error.to_string(), "something failed");
    }

    #[test]
    fn keeps_context() {
        let error = DomainError::new("boom", "BOOM").with_context("id", "1");
        assert_eq!(error.code(), "BOOM");
        assert_eq!(error.context().get("id"), Some(&Value::from("1")));
    }

    #[test]
    fn builds_a_helpful_not_found_message() {
        let error = DomainError::not_found("User");
        assert_eq!(error.to_string(), "User not found.");
        assert_eq!(error.code(), "ENTITY_NOT_FOUND");
        assert_eq!(
            error.context().get("entityName"),
            Some(&Value::from("User"))
        );
    }

    #[test]
    fn captures_the_failing_field() {
        let error = DomainError::validation("Email is invalid.").with_field("email");
        assert!(
            matches!(&error, DomainError::Validation { field: Some(field), .. } if field == "email")
        );
        assert_eq!(error.code(), "VALIDATION_ERROR");
    }

    #[test]
    fn hides_internal_details_from_context() {
        let error = DomainError::internal("database.users.insert.failed", "connection reset");
        assert_eq!(error.code(), "INTERNAL_ERROR");
        assert!(error.context().is_empty());
        assert_eq!(error.to_string(), "database.users.insert.failed");
    }
}
