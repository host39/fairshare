use std::io;
use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use fairshare_core::ports::blobs::BlobStore;
use fairshare_core::{DomainError, DomainResult};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

/// Files under a folder that only the server's user can read.
pub struct LocalBlobs {
    root: PathBuf,
}

impl LocalBlobs {
    /// Creates `root` when it is missing, so a folder the server may not write to stops it at
    /// start-up.
    pub async fn open(root: PathBuf) -> DomainResult<Self> {
        create_private(&root)
            .await
            .map_err(|error| DomainError::internal("storage.local.open.failed", error))?;
        Ok(Self { root })
    }

    /// Keys never lead out of the folder.
    fn path(&self, key: &str) -> io::Result<PathBuf> {
        let key = Path::new(key);
        let plain = |part| matches!(part, Component::Normal(_));
        if key.as_os_str().is_empty() || !key.components().all(plain) {
            return Err(io::ErrorKind::InvalidFilename.into());
        }
        Ok(self.root.join(key))
    }

    /// Writes next to the file and then renames, so nobody ever reads half a photo.
    async fn write(&self, key: &str, data: &[u8]) -> io::Result<()> {
        let path = self.path(key)?;
        let folder = path.parent().unwrap_or(&self.root);
        create_private(folder).await?;
        let draft = folder.join(format!(".upload-{}", Uuid::new_v4().simple()));
        let written = async {
            let mut file = fs::File::create(&draft).await?;
            file.write_all(data).await?;
            file.sync_all().await?;
            fs::rename(&draft, &path).await
        };
        let written = written.await;
        if written.is_err() {
            let _ = fs::remove_file(&draft).await;
        }
        written
    }
}

async fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(folder).await
}

/// `None` for a file that does not exist.
fn found<T>(result: io::Result<T>, key: &str) -> DomainResult<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(DomainError::internal(key, error)),
    }
}

#[async_trait]
impl BlobStore for LocalBlobs {
    async fn put(&self, key: &str, data: Vec<u8>, _content_type: &str) -> DomainResult<()> {
        self.write(key, &data)
            .await
            .map_err(|error| DomainError::internal("storage.local.put.failed", error))
    }

    async fn get(&self, key: &str) -> DomainResult<Option<Vec<u8>>> {
        let read = async { fs::read(self.path(key)?).await };
        found(read.await, "storage.local.get.failed")
    }

    async fn delete(&self, key: &str) -> DomainResult<()> {
        let removed = async { fs::remove_file(self.path(key)?).await };
        found(removed.await, "storage.local.delete.failed").map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use fairshare_core::BoxError;

    use super::*;

    #[tokio::test]
    async fn keeps_files_inside_its_folder() -> Result<(), BoxError> {
        let root = std::env::temp_dir().join(format!("fairshare-{}", Uuid::new_v4()));
        let store = LocalBlobs::open(root.join("receipts")).await?;
        assert_eq!(store.get("ab/photo.jpg").await?, None);
        for data in [b"one", b"two"] {
            store
                .put("ab/photo.jpg", data.to_vec(), "image/jpeg")
                .await?;
            assert_eq!(store.get("ab/photo.jpg").await?.as_deref(), Some(&data[..]));
        }
        assert_eq!(std::fs::read_dir(root.join("receipts/ab"))?.count(), 1);

        std::fs::write(root.join("secret"), "x")?;
        for key in ["../secret", "ab/../../secret", "/etc/hostname", ""] {
            assert!(store.get(key).await.is_err(), "{key}");
            assert!(store.put(key, vec![1], "").await.is_err(), "{key}");
            assert!(store.delete(key).await.is_err(), "{key}");
        }

        store.delete("ab/photo.jpg").await?;
        store.delete("ab/photo.jpg").await?;
        assert_eq!(store.get("ab/photo.jpg").await?, None);
        Ok(std::fs::remove_dir_all(root)?)
    }
}
