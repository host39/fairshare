//! The categories people made themselves. The built-in ones come with the config.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use fairshare_contracts::{
    CategoryEntry, CategoryInput, CategoryResponse, DetailsResponse, ListResponse,
};
use fairshare_core::domains::category::{self, Category};
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(update, delete))
}

/// The built-in categories, the person's own, and those on expenses the person can see.
#[utoipa::path(
    get, path = "/categories", tag = "categories", params(Page),
    responses((status = OK, body = ListResponse<CategoryEntry>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<CategoryEntry>>, HttpError> {
    let categories = &state.services.categories;
    let categories = categories.list(caller.person, page.open()).await?;
    Ok(Json(query::list(categories, |category| {
        view(category, caller.person)
    })))
}

/// Adds a category. Sending the same `id` again returns it instead of a second one.
#[utoipa::path(
    post, path = "/categories", tag = "categories", request_body = CategoryInput,
    responses((status = CREATED, body = DetailsResponse<CategoryEntry>))
)]
pub async fn create(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(body): JsonBody<CategoryInput>,
) -> Result<(StatusCode, Json<DetailsResponse<CategoryEntry>>), HttpError> {
    let categories = &state.services.categories;
    let category = categories.create(caller.person, input(body)).await?;
    let data = view(category, caller.person);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// Changes one of your own categories. What is left out stays.
#[utoipa::path(
    patch, path = "/categories/{categoryId}", tag = "categories",
    params(("categoryId" = String, Path)), request_body = CategoryInput,
    responses((status = OK, body = DetailsResponse<CategoryEntry>))
)]
pub async fn update(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<String>,
    JsonBody(body): JsonBody<CategoryInput>,
) -> Result<Json<DetailsResponse<CategoryEntry>>, HttpError> {
    let categories = &state.services.categories;
    let category = categories.update(caller.person, &id, input(body)).await?;
    Ok(Json(DetailsResponse {
        data: view(category, caller.person),
    }))
}

/// Deletes one of your own categories. Expenses keep it.
#[utoipa::path(
    delete, path = "/categories/{categoryId}", tag = "categories",
    params(("categoryId" = String, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn delete(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<String>,
) -> Result<StatusCode, HttpError> {
    state.services.categories.delete(caller.person, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn view(category: Category, viewer: Uuid) -> CategoryEntry {
    CategoryEntry {
        custom: category.owner.is_some(),
        mine: category.owner == Some(viewer),
        category: CategoryResponse {
            id: category.id,
            name: category.name,
            group: category.group,
            icon: category.icon,
        },
    }
}

pub fn input(input: CategoryInput) -> category::CategoryInput {
    category::CategoryInput {
        id: input.id,
        name: input.name,
        icon: input.icon,
        group: input.group,
    }
}
