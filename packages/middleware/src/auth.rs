//! The RSAuth adapter: who is calling, and the accounts behind people.
//!
//! RSAuth serves sign-in, sessions, tokens and account administration at `/api/auth`. The routes at
//! `/api/v1` sit behind [`authenticate`], which takes a session or a personal access token and puts
//! a [`Caller`] into the request. Apart from the composition root, nothing else names RSAuth.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::{Body, HttpBody as _};
use axum::extract::{FromRequest as _, FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::Response;
use fairshare_core::domains::person::{Account, PersonService};
use fairshare_core::domains::signup::{SignupService, Staff};
use fairshare_core::ports::accounts::Accounts;
use fairshare_core::{DomainError, DomainResult};
use rsauth::{
    ACCESS_TOKEN_PREFIX, AuthError, Principal, Role, RsAuth, Scope, User, UserId, bearer,
};
use uuid::Uuid;

use crate::error_handler::HttpError;
use crate::extract::RawBody;

/// The person making a request. Read from the database every time, so a disabled account, an ended
/// session or a revoked token loses access at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Caller {
    pub person: Uuid,
    pub account: Uuid,
    /// Missing for a personal access token.
    pub session: Option<Uuid>,
    pub is_encrypted: bool,
    role: Role,
}

impl Caller {
    pub fn staff(&self) -> Staff {
        Staff {
            person: self.person,
            is_administrator: self.role == Role::Administrator,
            is_manager: self.role == Role::Manager,
        }
    }

    pub fn role(&self) -> &'static str {
        self.role.as_str()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Self>().copied().ok_or_else(|| {
            DomainError::internal("middleware.auth.missing", "no caller on this route").into()
        })
    }
}

/// What the guards need.
#[derive(Clone)]
pub struct Gate {
    pub auth: RsAuth,
    pub accounts: Arc<AuthAccounts>,
    pub people: PersonService,
    pub signup: SignupService,
}

impl Gate {
    async fn principal(
        &self,
        headers: &HeaderMap,
        method: &Method,
    ) -> Result<Principal, AuthError> {
        let token = headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(bearer)
            .ok_or(AuthError::Unauthorized)?;
        if token.starts_with(ACCESS_TOKEN_PREFIX) {
            let scope = match *method {
                Method::GET | Method::HEAD => Scope::Read,
                _ => Scope::Write,
            };
            let tokens = self.auth.access_tokens().ok_or(AuthError::Unauthorized)?;
            return tokens.verify(token, scope).await;
        }
        self.auth.service().identify(token).await
    }

    async fn caller(&self, headers: &HeaderMap, method: &Method) -> Result<Caller, HttpError> {
        let principal = self.principal(headers, method).await?;
        if principal.pending {
            return Err(AuthError::AccountPending.into());
        }
        let account = principal.user_id.as_uuid();
        let person = match self.people.by_account(account).await? {
            Some(person) => person,
            None => {
                let account = self.accounts.account(account).await?;
                self.signup.enroll(&account).await?
            }
        };
        Ok(Caller {
            person: person.id,
            account,
            session: principal.session_id.map(|id| id.as_uuid()),
            is_encrypted: person.is_encrypted,
            role: principal.role,
        })
    }
}

/// Reads the whole body, up to the `DefaultBodyLimit` outside the guard. A client chooses when its
/// body arrives, so a guard checks the caller again after this: a session may have ended meanwhile.
async fn receive(request: Request) -> Result<Request, HttpError> {
    let (parts, body) = request.into_parts();
    let mut whole = Request::new(body);
    *whole.extensions_mut() = parts.extensions.clone();
    let RawBody(bytes) = RawBody::from_request(whole, &()).await?;
    Ok(Request::from_parts(parts, Body::from(bytes)))
}

/// Lets a signed-in person through, with a session or a personal access token.
pub async fn authenticate(
    State(gate): State<Gate>,
    mut request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    let mut caller = gate.caller(request.headers(), request.method()).await?;
    if !request.body().is_end_stream() {
        request = receive(request).await?;
        caller = gate.caller(request.headers(), request.method()).await?;
    }
    request.extensions_mut().insert(caller);
    Ok(next.run(request).await)
}

/// Keeps personal access tokens out of a route behind [`authenticate`]: a token never manages the
/// host or registers devices.
pub async fn sessions_only(
    caller: Caller,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    if caller.session.is_none() {
        return Err(
            DomainError::forbidden("Access tokens cannot do this. Sign in instead.").into(),
        );
    }
    Ok(next.run(request).await)
}

/// Keeps an encrypted account out of the routes for readable expenses, so an app that does not know
/// about its encryption never adds any.
pub async fn readable_only(
    caller: Caller,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    if caller.is_encrypted {
        return Err(DomainError::business_rule(
            "Your expenses are encrypted. Only the app can read and change them.",
            "ENCRYPTION_ON",
        )
        .into());
    }
    Ok(next.run(request).await)
}

/// Lets a signed-in account through that may still wait for approval, and hands its id on as
/// [`Applicant`].
pub async fn admit(
    State(gate): State<Gate>,
    mut request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    let mut principal = gate.principal(request.headers(), request.method()).await?;
    if !request.body().is_end_stream() {
        request = receive(request).await?;
        principal = gate.principal(request.headers(), request.method()).await?;
    }
    if principal.access.is_some() {
        return Err(AuthError::Unauthorized.into());
    }
    request.extensions_mut().insert(Applicant {
        account: principal.user_id.as_uuid(),
        is_pending: principal.pending,
        role: principal.role.as_str(),
    });
    Ok(next.run(request).await)
}

/// An account that may still wait for approval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Applicant {
    pub account: Uuid,
    pub is_pending: bool,
    pub role: &'static str,
}

impl<S: Send + Sync> FromRequestParts<S> for Applicant {
    type Rejection = HttpError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Self>().copied().ok_or_else(|| {
            DomainError::internal("middleware.auth.missing", "no applicant on this route").into()
        })
    }
}

/// RSAuth's accounts, as the domain sees them.
#[derive(Clone)]
pub struct AuthAccounts(RsAuth);

impl AuthAccounts {
    pub fn new(auth: RsAuth) -> Self {
        Self(auth)
    }

    pub async fn account(&self, id: Uuid) -> DomainResult<Account> {
        let user = self
            .0
            .service()
            .user(UserId::from(id))
            .await
            .map_err(broken)?
            .ok_or_else(|| DomainError::not_found("Account"))?;
        Ok(Account {
            id,
            email: user.verified_email().map(|email| email.as_str().to_owned()),
            name: user.display_name.to_string(),
        })
    }

    async fn matching(
        &self,
        accounts: &[Uuid],
        wanted: impl Fn(&User) -> bool,
    ) -> DomainResult<HashSet<Uuid>> {
        let ids: Vec<UserId> = accounts.iter().copied().map(UserId::from).collect();
        let users = self.0.service().users(&ids).await.map_err(broken)?;
        Ok(users
            .iter()
            .filter(|user| wanted(user))
            .map(|user| user.id.as_uuid())
            .collect())
    }
}

fn broken(error: AuthError) -> DomainError {
    DomainError::internal("middleware.accounts.failed", error)
}

#[async_trait]
impl Accounts for AuthAccounts {
    async fn active(&self, accounts: &[Uuid]) -> DomainResult<HashSet<Uuid>> {
        self.matching(accounts, User::is_active).await
    }

    async fn approve(&self, account: Uuid) -> DomainResult<()> {
        match self.0.service().approve(UserId::from(account)).await {
            Ok(_) => Ok(()),
            Err(AuthError::NotFound { .. }) => Err(DomainError::not_found("Account")),
            Err(error) => Err(broken(error)),
        }
    }

    async fn reject(&self, account: Uuid) -> DomainResult<()> {
        match self.0.service().reject(UserId::from(account)).await {
            Ok(()) | Err(AuthError::NotFound { .. }) => Ok(()),
            Err(error) => Err(broken(error)),
        }
    }

    async fn staff(&self, accounts: &[Uuid]) -> DomainResult<HashSet<Uuid>> {
        self.matching(accounts, |user| user.is_active() && user.role > Role::User)
            .await
    }
}
