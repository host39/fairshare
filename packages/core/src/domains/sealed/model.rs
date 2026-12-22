use jiff::Timestamp;
use uuid::Uuid;

/// How many records one request may write or read.
pub const MAX_BATCH: usize = 200;
/// The longest encrypted record, in characters.
pub const MAX_SEALED: usize = 512 << 10;
/// The largest encrypted file: a photo of 10 MB and what sealing adds.
pub const MAX_FILE: usize = 11 << 20;
/// How many characters of records one page holds, unless its first record is longer.
pub const PAGE_SIZE: usize = 4 << 20;
pub const MAX_RECORDS: i64 = 100_000;
/// How much one space may hold, files included.
pub const MAX_SPACE: i64 = 2 << 30;
/// How many groups one person may be in.
pub const MAX_SPACES: usize = 200;
/// How many people one space may know, those who asked to join included.
pub const MAX_PEOPLE: usize = 100;

/// The records of one account, or of a group.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Space {
    /// The account's id, or the id of the group that shares the key.
    pub id: Uuid,
    /// The account, for its own space.
    pub account: Option<Uuid>,
    /// Counts changes. Every saved record gets the next number.
    pub revision: i64,
    pub records: i64,
    pub size: i64,
    pub created_at: Timestamp,
}

impl Space {
    pub fn new(id: Uuid, account: Option<Uuid>, now: Timestamp) -> Self {
        Self {
            id,
            account,
            revision: 0,
            records: 0,
            size: 0,
            created_at: now,
        }
    }

    pub fn is_full(&self) -> bool {
        self.records > MAX_RECORDS || self.size > MAX_SPACE
    }
}

/// An encrypted record. A deleted one keeps its place, so other devices learn about it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub id: Uuid,
    pub space: Uuid,
    /// Counts the changes of this record.
    pub version: i64,
    pub revision: i64,
    /// The account that wrote it. `None` once that account is gone.
    pub author: Option<Uuid>,
    /// The key it is encrypted with. Empty when it is deleted.
    pub kid: String,
    /// `None` when it is deleted.
    pub sealed: Option<String>,
    pub updated_at: Timestamp,
}

impl Record {
    pub fn size(&self) -> i64 {
        let length = self.sealed.as_ref().map_or(0, String::len);
        i64::try_from(length).unwrap_or(i64::MAX)
    }
}

/// A change to a record.
#[derive(Clone, Debug, Default)]
pub struct Write {
    pub id: Uuid,
    /// The version the change was made to, 0 for a new record.
    pub base: i64,
    pub kid: String,
    /// `None` deletes it.
    pub sealed: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Saved {
    pub id: Uuid,
    pub version: i64,
}

/// What became of the changes a device sent. Those to records that changed meanwhile are not
/// saved.
#[derive(Clone, Debug, Default)]
pub struct Batch {
    pub saved: Vec<Saved>,
    pub conflicts: Vec<Record>,
}

/// Records in the order they changed.
#[derive(Clone, Debug)]
pub struct Page {
    pub records: Vec<Record>,
    /// Whether more follow the last one.
    pub has_more: bool,
}

/// An encrypted file, such as the photo of a receipt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct File {
    pub id: Uuid,
    /// `None` once its space is gone, until the clean-up removes it.
    pub space: Option<Uuid>,
    pub size: i64,
    pub key: String,
    pub created_at: Timestamp,
}

/// Someone who said yes to a group: they made it, or opened a link to it. They read it once one of
/// its managers gave them the key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Member {
    pub space: Uuid,
    pub account: Uuid,
    pub joined_at: Timestamp,
}

/// A link to a group. Only a hash of its token is kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invitation {
    pub space: Uuid,
    pub created_by: Uuid,
    pub token_hash: [u8; 32],
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
}

/// A new link, whose token is shown once.
#[derive(Clone, Debug)]
pub struct Issued {
    pub token: String,
    pub expires_at: Timestamp,
}
