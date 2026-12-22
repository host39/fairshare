/// A slice of items plus the total count. Use in services that return pages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaginatedResult<T> {
    pub items: Vec<T>,
    pub total: u64,
}

impl<T> PaginatedResult<T> {
    /// One page of a list that is already in memory.
    pub fn slice(items: Vec<T>, page: PaginationOptions) -> Self {
        let total = items.len();
        let skip = usize::try_from(page.offset).unwrap_or(usize::MAX);
        let take = page.limit.map_or(total, |limit| limit as usize);
        Self {
            items: items.into_iter().skip(skip).take(take).collect(),
            total: total as u64,
        }
    }
}

/// Which part of a list to return. Without a limit, everything after `offset`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PaginationOptions {
    pub limit: Option<u32>,
    pub offset: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_a_list() {
        let page = |limit, offset| {
            PaginatedResult::slice(vec![1, 2, 3], PaginationOptions { limit, offset }).items
        };
        assert_eq!(page(None, 0), [1, 2, 3]);
        assert_eq!(page(Some(1), 1), [2]);
        assert!(page(Some(5), 9).is_empty());
    }
}
