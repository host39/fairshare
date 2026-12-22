//! Photos of receipts, and reading them with the optional AI provider.

mod image;
mod repository;
pub(crate) mod scan;
pub(crate) mod service;

pub use crate::domains::receipt::image::ImageType;
pub use crate::domains::receipt::repository::{PendingReceipts, Receipt, ReceiptRepository};
pub use crate::domains::receipt::scan::{Scan, ScanItem, reconcile};
pub use crate::domains::receipt::service::{MAX_SIZE, ReceiptService};
