//! Query parameters several routes share.

use fairshare_contracts::ListResponse;
use fairshare_core::domains::expense::parse_date;
use fairshare_core::{
    DEFAULT_PAGE_SIZE, DomainError, DomainResult, MAX_PAGE_SIZE, PaginatedResult, PaginationOptions,
};
use jiff::civil::Date;
use serde::Deserialize;
use utoipa::IntoParams;

/// Which part of a list to return.
#[derive(Clone, Copy, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Page {
    /// How many entries to return, at most 200.
    limit: Option<u32>,
    /// How many entries to skip.
    #[serde(default)]
    offset: u32,
}

impl Page {
    /// For lists that keep growing: 50 entries unless asked otherwise.
    pub fn bounded(self) -> PaginationOptions {
        self.limited(Some(DEFAULT_PAGE_SIZE))
    }

    /// For lists that stay short: everything unless asked otherwise.
    pub fn open(self) -> PaginationOptions {
        self.limited(None)
    }

    fn limited(self, default: Option<u32>) -> PaginationOptions {
        PaginationOptions {
            limit: self
                .limit
                .map(|limit| limit.clamp(1, MAX_PAGE_SIZE))
                .or(default),
            offset: self.offset,
        }
    }
}

pub fn list<T, R>(result: PaginatedResult<T>, view: impl FnMut(T) -> R) -> ListResponse<R> {
    ListResponse {
        total: result.total,
        items: result.items.into_iter().map(view).collect(),
    }
}

/// A day such as `2026-12-31`.
pub fn date(name: &str, text: Option<&str>) -> DomainResult<Option<Date>> {
    text.map(|text| {
        parse_date(text).ok_or_else(|| {
            DomainError::invalid(name, format!("Write {name} as a date like 2026-12-31."))
        })
    })
    .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_pages() {
        let page = |limit| Page { limit, offset: 3 };
        assert_eq!(page(None).bounded().limit, Some(50));
        assert_eq!(page(None).open().limit, None);
        assert_eq!(page(Some(0)).open().limit, Some(1));
        assert_eq!(page(Some(9999)).bounded().limit, Some(200));
        assert_eq!(page(None).open().offset, 3);
    }

    #[test]
    fn reads_dates_one_way() {
        assert!(date("from", None).expect("nothing").is_none());
        assert!(date("from", Some("2026-02-28")).expect("a date").is_some());
        for text in ["", "2026-2-28", "2026-02-30", "2026-02-28T10:00:00"] {
            assert!(date("from", Some(text)).is_err(), "{text}");
        }
    }
}
