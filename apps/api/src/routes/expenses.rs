//! Expenses, payments and comments.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use fairshare_contracts::{
    CommentInput, CommentResponse, DetailsResponse, ExpenseInput, ExpenseResponse, ListResponse,
    PaymentInput, Share,
};
use fairshare_core::domains::expense::{self, Comment, Expense, ExpenseFilter, Kind};
use fairshare_core::domains::person::{Person, PersonService};
use fairshare_core::{DomainError, DomainResult};
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page, date};
use crate::routes::views::{self, split_value, stamp, version};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(get, delete))
        .routes(routes!(restore))
        .routes(routes!(comments, comment))
        .routes(routes!(delete_comment))
}

/// Routes that book money.
pub fn writes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create))
        .routes(routes!(update))
        .routes(routes!(pay))
}

#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct ExpenseQuery {
    /// Words in the description or the notes.
    #[serde(default)]
    q: String,
    #[serde(default)]
    category: String,
    /// `expense` or `payment`.
    kind: Option<String>,
    group_id: Option<Uuid>,
    /// Only what this friend takes part in.
    friend_id: Option<Uuid>,
    /// The first day, such as `2026-01-01`.
    from: Option<String>,
    /// The last day.
    to: Option<String>,
    /// Also returns deleted expenses.
    #[serde(default)]
    include_deleted: bool,
}

/// Expenses and payments, newest first.
#[utoipa::path(
    get, path = "/expenses", tag = "expenses", params(ExpenseQuery, Page),
    responses((status = OK, body = ListResponse<ExpenseResponse>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(filter): QueryParams<ExpenseQuery>,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<ExpenseResponse>>, HttpError> {
    let filter = ExpenseFilter {
        person: caller.person,
        group: filter.group_id,
        friend: filter.friend_id,
        query: filter.q,
        category: filter.category,
        kind: filter.kind.as_deref().map(kind).transpose()?,
        from: date("from", filter.from.as_deref())?,
        to: date("to", filter.to.as_deref())?,
        deleted: filter.include_deleted,
        page: page.bounded(),
    };
    let expenses = state.services.expenses.list(&filter).await?;
    Ok(Json(query::list(expenses, |expense| {
        view(expense, caller.person)
    })))
}

/// Adds an expense. Sending the same `id` again returns the expense instead of a second one.
#[utoipa::path(
    post, path = "/expenses", tag = "expenses", request_body = ExpenseInput,
    responses((status = CREATED, body = DetailsResponse<ExpenseResponse>))
)]
pub async fn create(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<ExpenseInput>,
) -> Result<(StatusCode, Json<DetailsResponse<ExpenseResponse>>), HttpError> {
    let expense = state
        .services
        .expenses
        .create(caller.person, expense_input(input)?)
        .await?;
    let data = view(expense, caller.person);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// One expense or payment.
#[utoipa::path(
    get, path = "/expenses/{expenseId}", tag = "expenses", params(("expenseId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<ExpenseResponse>))
)]
pub async fn get(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<ExpenseResponse>>, HttpError> {
    let expense = state.services.expenses.get(caller.person, id).await?;
    Ok(Json(DetailsResponse {
        data: view(expense, caller.person),
    }))
}

/// Replaces an expense. With `updatedAt`, the change is refused when someone else was faster.
#[utoipa::path(
    put, path = "/expenses/{expenseId}", tag = "expenses", params(("expenseId" = Uuid, Path)),
    request_body = ExpenseInput,
    responses((status = OK, body = DetailsResponse<ExpenseResponse>))
)]
pub async fn update(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(input): JsonBody<ExpenseInput>,
) -> Result<Json<DetailsResponse<ExpenseResponse>>, HttpError> {
    let expense = state
        .services
        .expenses
        .update(caller.person, id, expense_input(input)?)
        .await?;
    Ok(Json(DetailsResponse {
        data: view(expense, caller.person),
    }))
}

/// Deletes an expense. It can be restored.
#[utoipa::path(
    delete, path = "/expenses/{expenseId}", tag = "expenses", params(("expenseId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn delete(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.expenses.delete(caller.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Brings a deleted expense back.
#[utoipa::path(
    post, path = "/expenses/{expenseId}/restore", tag = "expenses",
    params(("expenseId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<ExpenseResponse>))
)]
pub async fn restore(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<ExpenseResponse>>, HttpError> {
    let expense = state.services.expenses.restore(caller.person, id).await?;
    Ok(Json(DetailsResponse {
        data: view(expense, caller.person),
    }))
}

/// Records that one person paid another back.
#[utoipa::path(
    post, path = "/payments", tag = "expenses", request_body = PaymentInput,
    responses((status = CREATED, body = DetailsResponse<ExpenseResponse>))
)]
pub async fn pay(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<PaymentInput>,
) -> Result<(StatusCode, Json<DetailsResponse<ExpenseResponse>>), HttpError> {
    let input = expense::PaymentInput {
        id: input.id,
        group: input.group_id,
        from: input.from_user_id,
        to: input.to_user_id,
        amount: input.amount,
        currency: input.currency,
        date: input.date,
        notes: input.notes,
    };
    let payment = state
        .services
        .expenses
        .record_payment(caller.person, input)
        .await?;
    let data = view(payment, caller.person);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// What people wrote about an expense, oldest first.
#[utoipa::path(
    get, path = "/expenses/{expenseId}/comments", tag = "expenses",
    params(("expenseId" = Uuid, Path), Page),
    responses((status = OK, body = ListResponse<CommentResponse>))
)]
pub async fn comments(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<CommentResponse>>, HttpError> {
    let services = &state.services;
    let comments = services
        .expenses
        .comments(caller.person, id, page.open())
        .await?;
    Ok(Json(query::list(comments, |(comment, person)| {
        comment_view(&services.people, comment, &person)
    })))
}

/// Comments on an expense.
#[utoipa::path(
    post, path = "/expenses/{expenseId}/comments", tag = "expenses",
    params(("expenseId" = Uuid, Path)), request_body = CommentInput,
    responses((status = CREATED, body = DetailsResponse<CommentResponse>))
)]
pub async fn comment(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(input): JsonBody<CommentInput>,
) -> Result<(StatusCode, Json<DetailsResponse<CommentResponse>>), HttpError> {
    let services = &state.services;
    let (comment, person) = services
        .expenses
        .comment(caller.person, id, &input.body)
        .await?;
    let data = comment_view(&services.people, comment, &person);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// Deletes one of your own comments.
#[utoipa::path(
    delete, path = "/comments/{commentId}", tag = "expenses", params(("commentId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn delete_comment(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    let expenses = &state.services.expenses;
    expenses.delete_comment(caller.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn kind(text: &str) -> DomainResult<Kind> {
    text.parse()
        .map_err(|_| DomainError::invalid("kind", "Kind is expense or payment."))
}

/// An expense as `person` sees it.
fn view(expense: Expense, person: Uuid) -> ExpenseResponse {
    let my_balance = expense.net(person);
    ExpenseResponse {
        id: expense.id,
        group_id: expense.group,
        kind: expense.kind.as_str().to_owned(),
        description: expense.description,
        category: expense.category,
        currency: expense.currency.to_owned(),
        total: expense.total,
        date: expense.date.to_string(),
        notes: expense.notes,
        split_method: expense.method.as_str().to_owned(),
        shares: expense
            .shares
            .iter()
            .map(|share| Share {
                user_id: share.person,
                paid: share.paid,
                owed: share.owed,
                value: split_value(&share.value),
            })
            .collect(),
        items: views::items(expense.items),
        tax: expense.tax,
        tip: expense.tip,
        receipt_id: expense.receipt,
        recurrence: expense.recurrence.as_str().to_owned(),
        next_date: expense.next_date.map(|date| date.to_string()),
        anchor_day: expense.anchor_day,
        created_by: expense.created_by,
        updated_by: expense.updated_by,
        created_at: stamp(expense.created_at),
        updated_at: version(expense.updated_at),
        deleted: expense.deleted_at.is_some(),
        comment_count: expense.comments,
        my_balance,
    }
}

fn comment_view(people: &PersonService, comment: Comment, person: &Person) -> CommentResponse {
    CommentResponse {
        id: comment.id,
        expense_id: comment.expense,
        user: views::user(people, person),
        body: comment.body,
        created_at: stamp(comment.created_at),
    }
}

pub fn expense_input(input: ExpenseInput) -> DomainResult<expense::ExpenseInput> {
    let updated_at = input
        .updated_at
        .map(|text| {
            text.parse().map_err(|_| {
                DomainError::invalid("updatedAt", "Use the updatedAt the expense came with.")
            })
        })
        .transpose()?;
    Ok(expense::ExpenseInput {
        id: input.id,
        group: input.group_id,
        description: input.description,
        currency: input.currency,
        total: input.total,
        date: input.date,
        category: input.category,
        notes: input.notes,
        method: input.split_method,
        payers: input
            .payers
            .into_iter()
            .map(|payer| expense::Payer {
                person: payer.user_id,
                amount: payer.amount,
            })
            .collect(),
        splits: input
            .splits
            .into_iter()
            .map(|split| expense::SplitInput {
                person: split.user_id,
                value: split.value.unwrap_or_default(),
            })
            .collect(),
        items: input
            .items
            .into_iter()
            .map(|item| expense::Item {
                name: item.name,
                amount: item.amount,
                people: item.user_ids,
            })
            .collect(),
        tax: input.tax,
        tip: input.tip,
        receipt: input.receipt_id,
        recurrence: input.recurrence,
        updated_at,
    })
}
