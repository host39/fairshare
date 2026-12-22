//! A group's expenses as a spreadsheet.

use std::fmt::Write as _;

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, Response};
use fairshare_core::domains::expense::{ExportRow, ExportTable};
use fairshare_core::shared::money::plain;
use fairshare_middleware::{Caller, HttpError, PathParams};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(export))
}

/// Every expense and payment of a group as CSV, with a column per person.
#[utoipa::path(
    get, path = "/groups/{groupId}/export", tag = "groups", params(("groupId" = Uuid, Path)),
    responses((status = OK, content_type = "text/csv", body = String))
)]
pub async fn export(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Response<Body>, HttpError> {
    let (group, csv) = state
        .services
        .expenses
        .export::<String>(caller.person, id, head, row)
        .await?;
    let mut response = Response::new(Body::from(csv));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(CONTENT_DISPOSITION, attachment(&group));
    Ok(response)
}

/// Names the file after the group. A header takes ASCII only, so other letters are also given in
/// the encoded form browsers prefer.
fn attachment(name: &str) -> HeaderValue {
    let is_safe = |symbol: char| {
        (symbol.is_ascii_graphic() || symbol == ' ') && !matches!(symbol, '"' | '\\' | '/')
    };
    let ascii: String = name
        .chars()
        .map(|symbol| if is_safe(symbol) { symbol } else { '_' })
        .collect();
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    HeaderValue::try_from(format!(
        "attachment; filename=\"{ascii}.csv\"; filename*=UTF-8''{encoded}.csv"
    ))
    .unwrap_or(HeaderValue::from_static("attachment"))
}

fn head(csv: &mut String, table: &ExportTable) {
    let columns = [
        "Date",
        "Description",
        "Category",
        "Kind",
        "Currency",
        "Cost",
    ];
    let people = table.people.iter().map(|person| text(&person.name));
    line(csv, columns.into_iter().map(str::to_owned).chain(people));
}

fn row(csv: &mut String, row: &ExportRow) {
    let cells = [
        row.date.to_string(),
        text(&row.description),
        text(&row.category),
        row.kind.as_str().to_owned(),
        row.currency.to_owned(),
        plain(row.total, row.currency),
    ];
    let nets = row.nets.iter().map(|net| plain(*net, row.currency));
    line(csv, cells.into_iter().chain(nets));
}

/// Keeps a spreadsheet from running text as a formula. Amounts never pass through here, since a
/// negative one must stay a number.
fn text(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

fn line(csv: &mut String, cells: impl Iterator<Item = String>) {
    for (index, cell) in cells.enumerate() {
        if index > 0 {
            csv.push(',');
        }
        if cell.contains([',', '"', '\n', '\r']) || cell.starts_with(' ') {
            let _ = write!(csv, "\"{}\"", cell.replace('"', "\"\""));
        } else {
            csv.push_str(&cell);
        }
    }
    csv.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defuses_formulas_in_text() {
        for typed in ["=1+1", "+1", "-1", "@SUM(A1)", "\t=1", "\r=1"] {
            assert_eq!(text(typed), format!("'{typed}"));
        }
        assert_eq!(text("Dinner = fun"), "Dinner = fun");
    }

    #[test]
    fn quotes_cells_that_need_it() {
        let mut csv = String::new();
        let cells = ["plain", "a,b", "say \"hi\"", "two\nlines", " space", ""];
        line(&mut csv, cells.into_iter().map(str::to_owned));
        assert_eq!(
            csv,
            "plain,\"a,b\",\"say \"\"hi\"\"\",\"two\nlines\",\" space\",\n"
        );
    }

    #[test]
    fn names_the_file_after_the_group() {
        assert_eq!(
            attachment("Trip \"é\"\r\n"),
            "attachment; filename=\"Trip _____.csv\"; filename*=UTF-8''Trip%20%22%C3%A9%22%0D%0A.csv"
        );
    }
}
