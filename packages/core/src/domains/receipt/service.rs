use std::sync::Arc;

use jiff::SignedDuration;
use uuid::Uuid;

use crate::domains::expense::category_ids;
use crate::domains::receipt::image::ImageType;
use crate::domains::receipt::repository::Receipt;
use crate::domains::receipt::scan::Scan;
use crate::ports::assistant::{Assistant, Image, ReceiptInput};
use crate::ports::blobs::BlobStore;
use crate::ports::store::Runtime;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;

/// The largest photo, 10 MB.
pub const MAX_SIZE: usize = 10 << 20;

// Receipts no expense uses are kept for a day, long enough to finish the expense they were
// uploaded for, and each person can have only so many of them.
const MAX_PENDING: u64 = 50;
const MAX_PENDING_SIZE: u64 = 200 << 20;
const PENDING_TTL: SignedDuration = SignedDuration::from_hours(24);
const CLEANUP_BATCH: u32 = 100;

#[derive(Clone)]
pub struct ReceiptService {
    runtime: Runtime,
    blobs: Arc<dyn BlobStore>,
    /// `None` when the host set up no AI provider.
    assistant: Option<Arc<dyn Assistant>>,
}

impl ReceiptService {
    pub fn new(
        runtime: Runtime,
        blobs: Arc<dyn BlobStore>,
        assistant: Option<Arc<dyn Assistant>>,
    ) -> Self {
        Self {
            runtime,
            blobs,
            assistant,
        }
    }

    pub async fn upload(&self, actor: Uuid, data: Vec<u8>) -> DomainResult<Receipt> {
        self.save(actor, data, true).await
    }

    /// [`upload`](Self::upload) for someone who brings back all their receipts at once, so there
    /// is no limit on how many wait for their expense.
    pub async fn restore(&self, actor: Uuid, data: Vec<u8>) -> DomainResult<Receipt> {
        self.save(actor, data, false).await
    }

    async fn save(&self, actor: Uuid, data: Vec<u8>, is_limited: bool) -> DomainResult<Receipt> {
        if data.is_empty() {
            return Err(DomainError::invalid("file", "The file is empty."));
        }
        if data.len() > MAX_SIZE {
            return Err(DomainError::invalid(
                "file",
                "Receipts are limited to 10 MB.",
            ));
        }
        let image = ImageType::sniff(&data).ok_or_else(|| {
            DomainError::invalid("file", "Upload a JPEG, PNG, WebP or HEIC image.")
        })?;
        let mut work = self.runtime.begin().await?;
        let id = Uuid::new_v4();
        let receipt = Receipt {
            id,
            uploaded_by: actor,
            image,
            size: data.len() as u64,
            key: format!(
                "receipts/{}/{id}.{}",
                work.today().strftime("%Y/%m"),
                image.extension()
            ),
            created_at: work.now,
        };
        let pending = work.db.pending_receipts(actor).await?;
        let is_over =
            pending.count >= MAX_PENDING || pending.size + receipt.size > MAX_PENDING_SIZE;
        if is_limited && is_over {
            return Err(DomainError::conflict(
                "You have too many receipts that are not on an expense yet. Add them to expenses, or try again tomorrow.",
            ));
        }
        // The row comes first, so the clean-up finds the image even when storing it stops
        // halfway.
        work.db.insert_receipt(&receipt).await?;
        work.commit().await?;
        let stored = self.blobs.put(&receipt.key, data, image.content_type());
        if let Err(error) = stored.await {
            if let Err(undo) = self.discard(&receipt).await {
                tracing::warn!(error = &undo as &dyn std::error::Error, %id, "receipts.upload.undo.failed");
            }
            return Err(error);
        }
        Ok(receipt)
    }

    /// The receipt and its photo, if `actor` may see it.
    pub async fn open(&self, actor: Uuid, id: Uuid) -> DomainResult<(Receipt, Vec<u8>)> {
        let missing = || DomainError::not_found("Receipt");
        let receipt = self.runtime.begin().await?.db.receipt(id, actor).await?;
        let receipt = receipt.ok_or_else(missing)?;
        // The photo can be lost, for example when a backup of the database was restored without
        // its files.
        let data = self.blobs.get(&receipt.key).await?.ok_or_else(missing)?;
        Ok((receipt, data))
    }

    /// The receipt and its photo for the AI provider.
    pub(crate) async fn image(&self, actor: Uuid, id: Uuid) -> DomainResult<(Receipt, Image)> {
        let (receipt, data) = self.open(actor, id).await?;
        if receipt.image == ImageType::Heic {
            return Err(DomainError::invalid(
                "receiptId",
                "AI can read JPEG, PNG and WebP photos.",
            ));
        }
        let content_type = receipt.image.content_type();
        Ok((receipt, Image { data, content_type }))
    }

    /// Reads a receipt with the AI provider. `currency` is the one its amounts are probably in.
    pub async fn scan(&self, actor: Uuid, id: Uuid, currency: &str) -> DomainResult<Scan> {
        let assistant = self.assistant.as_ref().ok_or_else(ai_disabled)?;
        // It becomes part of the instructions, so only a known code gets there.
        let currency = match currency {
            "" => None,
            code => Some(
                money::lookup(code)
                    .ok_or_else(|| DomainError::invalid("currency", "Unsupported currency."))?
                    .code,
            ),
        };
        let (_, image) = self.image(actor, id).await?;
        let input = ReceiptInput {
            image,
            currency,
            categories: category_ids(),
        };
        let extract = assistant.read_receipt(input).await?;
        Ok(Scan::new(extract, currency.unwrap_or_default()))
    }

    /// Removes the receipts no expense used within a day of their upload.
    pub async fn clean_up(&self) -> DomainResult<()> {
        let cutoff = self.runtime.now() - PENDING_TTL;
        loop {
            let mut work = self.runtime.begin().await?;
            let stale = work.db.stale_receipts(cutoff, CLEANUP_BATCH).await?;
            drop(work);
            let mut failed = None;
            for receipt in &stale {
                // One that cannot be removed does not hold up the others.
                if let Err(error) = self.discard(receipt).await {
                    failed = Some(error);
                }
            }
            // Stops at a failure, so the next batch does not try the same ones at once.
            if let Some(error) = failed {
                return Err(error);
            }
            if stale.len() < CLEANUP_BATCH as usize {
                return Ok(());
            }
        }
    }

    /// Removes a receipt that no expense uses, with its photo. When the photo cannot be removed,
    /// both stay for the next clean-up.
    async fn discard(&self, receipt: &Receipt) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        if work.db.delete_receipt(receipt.id).await? {
            self.blobs.delete(&receipt.key).await?;
        }
        work.commit().await
    }
}

pub(crate) fn ai_disabled() -> DomainError {
    DomainError::unavailable("AI features are not enabled on this server.", "AI_DISABLED")
}
