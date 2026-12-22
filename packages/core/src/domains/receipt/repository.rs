use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::receipt::image::ImageType;
use crate::shared::errors::DomainResult;

/// An uploaded photo. The image itself is in the blob store.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub id: Uuid,
    pub uploaded_by: Uuid,
    pub image: ImageType,
    pub size: u64,
    /// Where the blob store has it.
    pub key: String,
    pub created_at: Timestamp,
}

/// The receipts someone uploaded that no expense uses. One on a deleted expense is used, since
/// the expense can be restored.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PendingReceipts {
    pub count: u64,
    pub size: u64,
}

#[async_trait]
pub trait ReceiptRepository {
    async fn insert_receipt(&mut self, receipt: &Receipt) -> DomainResult<()>;
    /// The receipt, if `person` uploaded it or can see an expense that uses it.
    async fn receipt(&mut self, id: Uuid, person: Uuid) -> DomainResult<Option<Receipt>>;
    /// Whether `person` uploaded the receipt. Keeps it until the transaction ends.
    async fn hold_receipt(&mut self, id: Uuid, person: Uuid) -> DomainResult<bool>;
    /// Holds the count until the transaction ends, so uploads at the same time count each other.
    async fn pending_receipts(&mut self, person: Uuid) -> DomainResult<PendingReceipts>;
    /// Receipts from before `cutoff` that no expense uses.
    async fn stale_receipts(&mut self, cutoff: Timestamp, limit: u32)
    -> DomainResult<Vec<Receipt>>;
    /// Removes the receipt unless an expense uses it by now, and says whether it did.
    async fn delete_receipt(&mut self, id: Uuid) -> DomainResult<bool>;
}
