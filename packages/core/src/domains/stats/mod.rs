//! Sums of spending for charts. Payments never count.

mod service;

pub use crate::domains::stats::service::{
    CategorySpend, MemberSpend, MonthSpend, Spending, Stats, StatsQuery, StatsRepository,
    StatsService,
};
