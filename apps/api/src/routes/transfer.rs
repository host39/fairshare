//! Moves what someone kept on their device to the server.

use axum::Json;
use axum::extract::{DefaultBodyLimit, State};
use fairshare_contracts::{
    DetailsResponse, ImportCategory, ImportComment, ImportExpense, ImportGroup, ImportInput,
    ImportResponse,
};
use fairshare_core::domains::expense::{Comment, Kind};
use fairshare_core::domains::import::{self, Bundle, ImportPerson, Imported};
use fairshare_core::{DomainError, DomainResult};
use fairshare_middleware::{Caller, HttpError, JsonBody};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::{categories, expenses, groups, views};

pub const MAX_BODY: usize = 16 << 20;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(import))
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

/// Imports people, categories, groups and expenses, all or nothing. Running the same import again
/// changes nothing.
#[utoipa::path(
    post, path = "/import", tag = "account", request_body = ImportInput,
    responses((status = OK, body = DetailsResponse<ImportResponse>))
)]
pub async fn import(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<ImportInput>,
) -> Result<Json<DetailsResponse<ImportResponse>>, HttpError> {
    let imported = state
        .services
        .import
        .run(caller.person, bundle(input)?)
        .await?;
    Ok(Json(DetailsResponse {
        data: view(imported),
    }))
}

pub fn view(imported: Imported) -> ImportResponse {
    ImportResponse {
        people: views::ids(imported.people),
        categories: imported.categories,
        groups: imported.groups,
        expenses: imported.expenses,
    }
}

pub fn bundle(input: ImportInput) -> DomainResult<Bundle> {
    Ok(Bundle {
        me: input.me_id,
        people: input
            .people
            .into_iter()
            .map(|person| ImportPerson {
                id: person.id,
                name: person.name,
                email: person.email,
            })
            .collect(),
        categories: each("categories", input.categories, category)?,
        groups: each("groups", input.groups, group)?,
        expenses: each("expenses", input.expenses, expense)?,
        comments: each("comments", input.comments, comment)?,
    })
}

/// Converts a list. An error names the entry it is about, such as `expenses[3].total`.
fn each<T, R>(
    list: &str,
    entries: Vec<T>,
    convert: impl Fn(T) -> DomainResult<R>,
) -> DomainResult<Vec<R>> {
    entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| {
            convert(entry).map_err(|error| match error {
                DomainError::Validation {
                    message,
                    field: Some(field),
                    ..
                } => DomainError::invalid(format!("{list}[{index}].{field}"), message),
                other => other,
            })
        })
        .collect()
}

fn category(entry: ImportCategory) -> DomainResult<import::ImportCategory> {
    if entry.category.id.is_none() {
        return Err(DomainError::invalid(
            "id",
            "Every imported category needs its id.",
        ));
    }
    Ok(import::ImportCategory {
        input: categories::input(entry.category),
        is_deleted: entry.deleted,
    })
}

fn group(entry: ImportGroup) -> DomainResult<import::ImportGroup> {
    Ok(import::ImportGroup {
        id: entry.id,
        patch: groups::patch(entry.group)?,
        members: entry.member_ids,
        former: entry.former_member_ids,
    })
}

fn expense(entry: ImportExpense) -> DomainResult<import::ImportExpense> {
    if entry.expense.id.is_none() {
        return Err(DomainError::invalid(
            "id",
            "Every imported expense needs its id.",
        ));
    }
    Ok(import::ImportExpense {
        kind: match entry.kind.as_str() {
            "" => Kind::Expense,
            kind => expenses::kind(kind)?,
        },
        input: expenses::expense_input(entry.expense)?,
    })
}

fn comment(entry: ImportComment) -> DomainResult<Comment> {
    Ok(Comment {
        id: entry.id,
        expense: entry.expense_id,
        person: entry.user_id,
        body: entry.body,
        created_at: entry
            .created_at
            .parse()
            .map_err(|_| DomainError::invalid("createdAt", "This is not a time."))?,
    })
}
