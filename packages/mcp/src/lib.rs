//! Fairshare for AI assistants, over the Model Context Protocol.
//!
//! The tools are a client of the HTTP API at `/api/v1`: every call carries the caller's own token
//! and goes through the same checks as the apps. How a request gets there is a [`Transport`], in
//! process for the server's `/mcp` and over HTTPS for the program on someone's computer.

mod api;
mod server;
mod tools;

pub use crate::api::{Transport, TransportError};
pub use crate::server::{FairshareMcp, bearer};
