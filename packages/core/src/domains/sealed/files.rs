use uuid::Uuid;

use crate::domains::sealed::model::{File, MAX_FILE};
use crate::domains::sealed::service::{SealedService, admit, full, missing};
use crate::shared::errors::{DomainError, DomainResult};

const BATCH: u32 = 100;

impl SealedService {
    /// Keeps an encrypted file under an id its device chose.
    pub async fn put_file(
        &self,
        account: Uuid,
        space: Uuid,
        id: Uuid,
        kid: &str,
        data: Vec<u8>,
    ) -> DomainResult<()> {
        if data.is_empty() || data.len() > MAX_FILE {
            return Err(DomainError::invalid(
                "file",
                "Receipts are limited to 10 MB.",
            ));
        }
        admit(&self.place(account, space).await?, kid)?;
        let mut work = self.runtime.begin().await?;
        let mut target = work.db.lock_space(space).await?.ok_or_else(missing)?;
        let file = File {
            id,
            space: Some(space),
            size: i64::try_from(data.len()).unwrap_or(i64::MAX),
            key: format!("sealed/{space}/{id}"),
            created_at: work.now,
        };
        if !work.db.insert_file(&file).await? {
            return Err(DomainError::taken());
        }
        target.size += file.size;
        if target.is_full() {
            return Err(full());
        }
        work.db.update_space(&target).await?;
        // The row comes first, so the clean-up finds the file even when storing it stops halfway.
        work.commit().await?;
        let stored = self.blobs.put(&file.key, data, "application/octet-stream");
        if let Err(error) = stored.await {
            if let Err(undo) = self.delete_file(account, space, id).await {
                tracing::warn!(error = &undo as &dyn std::error::Error, %id, "sealed.files.undo.failed");
            }
            return Err(error);
        }
        Ok(())
    }

    pub async fn open_file(&self, account: Uuid, space: Uuid, id: Uuid) -> DomainResult<Vec<u8>> {
        let missing = || DomainError::not_found("File");
        self.place(account, space).await?;
        let file = self.runtime.begin().await?.db.file(space, id).await?;
        let file = file.ok_or_else(missing)?;
        self.blobs.get(&file.key).await?.ok_or_else(missing)
    }

    /// Succeeds when there is no such file.
    pub async fn delete_file(&self, account: Uuid, space: Uuid, id: Uuid) -> DomainResult<()> {
        self.place(account, space).await?;
        let mut work = self.runtime.begin().await?;
        let mut target = work.db.lock_space(space).await?.ok_or_else(missing)?;
        let Some(file) = work.db.file(space, id).await? else {
            return Ok(());
        };
        target.size -= file.size;
        work.db.update_space(&target).await?;
        work.db.delete_file(id).await?;
        self.blobs.delete(&file.key).await?;
        work.commit().await
    }

    pub(super) async fn sweep(&self) -> DomainResult<()> {
        loop {
            let files = self.runtime.begin().await?.db.orphaned_files(BATCH).await?;
            for file in &files {
                self.blobs.delete(&file.key).await?;
                let mut work = self.runtime.begin().await?;
                work.db.delete_file(file.id).await?;
                work.commit().await?;
            }
            if files.len() < BATCH as usize {
                return Ok(());
            }
        }
    }
}
