//! The app's door to RSAuth's client library, which has all the cryptography. A call is a JSON
//! request with bytes beside it, and so is the answer ([`call`]). `ffi` carries both over the C
//! ABI, the same one on phones and in the browser.
//!
//! Requests and answers hold keys: nothing here logs them, and `ffi` wipes their memory.

mod error;
mod ffi;
mod groups;
mod random;
mod records;
mod vault;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::Failure;

/// An answer: JSON, and bytes for files.
#[derive(Debug)]
pub struct Reply {
    pub json: Vec<u8>,
    pub data: Vec<u8>,
}

#[derive(Deserialize)]
struct Request {
    /// What to do, one of the names in [`run`].
    name: String,
    #[serde(default)]
    input: Value,
}

/// Runs a request. The answer is `{ "ok": ... }` or `{ "error": { "name", "message" } }`.
pub fn call(request: &[u8], data: &[u8]) -> Reply {
    let (body, data) = match run(request, data) {
        Ok((ok, data)) => (json!({ "ok": ok }), data),
        Err(failure) => (json!({ "error": failure }), Vec::new()),
    };
    Reply {
        json: serde_json::to_vec(&body).unwrap_or_default(),
        data,
    }
}

fn run(request: &[u8], data: &[u8]) -> Result<(Value, Vec<u8>), Failure> {
    let Request { name, input } = serde_json::from_slice(request)?;
    let answer = match name.as_str() {
        "createVault" => plain(input, vault::create),
        "unlock" => plain(input, vault::unlock),
        "standing" => plain(input, vault::standing),
        "changeVault" => plain(input, vault::change),
        "disableVault" => plain(input, vault::disable),
        "createSharing" => plain(input, groups::create_sharing),
        "openSharing" => plain(input, groups::open_sharing),
        "saveSharing" => plain(input, groups::save_sharing),
        "keyCode" => plain(input, groups::code),
        "acceptKey" => plain(input, groups::accept),
        "createGroup" => plain(input, groups::create),
        "openGroup" => plain(input, groups::open),
        "changeGroup" => plain(input, groups::change),
        "seal" => plain(input, records::seal),
        "open" => plain(input, records::open),
        "sealFile" => return records::seal_file(serde_json::from_value(input)?, data),
        "openFile" => return records::open_file(serde_json::from_value(input)?, data),
        _ => Err(Failure::invalid(format!("no such request: {name}"))),
    };
    Ok((answer?, Vec::new()))
}

fn plain<I: DeserializeOwned, O: Serialize>(
    input: Value,
    handle: impl FnOnce(I) -> Result<O, Failure>,
) -> Result<Value, Failure> {
    Ok(serde_json::to_value(handle(serde_json::from_value(
        input,
    )?)?)?)
}
