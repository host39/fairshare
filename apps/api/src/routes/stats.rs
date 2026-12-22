//! Spending over time.

use axum::Json;
use axum::extract::State;
use fairshare_contracts::{
    CategoryAmount, DetailsResponse, MemberSpend, MonthAmount, StatsResponse,
};
use fairshare_core::domains::stats::StatsQuery;
use fairshare_middleware::{Caller, HttpError, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::date;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(summary))
}

#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct SpendingQuery {
    /// The group's or the person's own currency when left out.
    #[serde(default)]
    currency: String,
    group_id: Option<Uuid>,
    /// The first day, such as `2026-01-01`.
    from: Option<String>,
    /// The last day.
    to: Option<String>,
}

/// Spending by category, month and member, in one currency.
#[utoipa::path(
    get, path = "/stats", tag = "stats", params(SpendingQuery),
    responses((status = OK, body = DetailsResponse<StatsResponse>))
)]
pub async fn summary(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(query): QueryParams<SpendingQuery>,
) -> Result<Json<DetailsResponse<StatsResponse>>, HttpError> {
    let stats = state
        .services
        .stats
        .summary(StatsQuery {
            person: caller.person,
            group: query.group_id,
            currency: query.currency,
            from: date("from", query.from.as_deref())?,
            to: date("to", query.to.as_deref())?,
        })
        .await?;
    Ok(Json(DetailsResponse {
        data: StatsResponse {
            currency: stats.currency.to_owned(),
            total_spent: stats.total,
            by_category: stats
                .categories
                .into_iter()
                .map(|spend| CategoryAmount {
                    category: spend.category,
                    name: spend.name,
                    amount: spend.amount,
                })
                .collect(),
            by_month: stats
                .months
                .into_iter()
                .map(|spend| MonthAmount {
                    month: spend.month,
                    amount: spend.amount,
                })
                .collect(),
            by_member: stats
                .members
                .into_iter()
                .map(|spend| MemberSpend {
                    user_id: spend.person,
                    paid: spend.paid,
                    owed: spend.owed,
                })
                .collect(),
        },
    }))
}
