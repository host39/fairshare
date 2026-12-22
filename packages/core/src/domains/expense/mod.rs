//! Shared costs and settle-up payments: how they are split, repeated, discussed and exported. A
//! payment is an expense of its own kind, so balances come from one ledger.

mod access;
mod category;
mod comments;
mod export;
mod model;
mod payment;
mod recurrence;
mod recurring;
mod repository;
mod service;
mod split;

pub use crate::domains::expense::category::{
    BUILT_IN, BuiltIn, DEFAULT_CATEGORY, PAYMENT_CATEGORY, built_in, category_ids, custom_id,
    is_custom,
};
pub(crate) use crate::domains::expense::comments::restore_comment;
pub use crate::domains::expense::comments::{Comment, MAX_COMMENTS};
pub use crate::domains::expense::export::{ExportRow, ExportTable};
pub use crate::domains::expense::model::{Expense, Item, Kind, Method, Share};
pub use crate::domains::expense::payment::PaymentInput;
pub use crate::domains::expense::recurrence::{CATCH_UP, Recurrence};
pub use crate::domains::expense::recurring::RecurringPass;
pub use crate::domains::expense::repository::{
    CommentRepository, Due, ExpenseFilter, ExpenseRepository,
};
pub use crate::domains::expense::service::{ExpenseService, create, record_payment};
pub use crate::domains::expense::split::{
    ExpenseInput, MAX_TOTAL, Normalized, Payer, SplitInput, minor_units, normalize, parse_date,
};
