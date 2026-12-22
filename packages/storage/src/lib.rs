//! Where receipt photos are kept: on the local disk, or in an S3-compatible bucket. The database
//! crate has a third store, for hosts that have neither.

mod local;
mod s3;

pub use crate::local::LocalBlobs;
pub use crate::s3::{S3Blobs, S3Config};
