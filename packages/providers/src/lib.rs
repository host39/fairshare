//! Adapters for services outside the server: AI models that read receipts, and exchange rates.
//!
//! What a service answers never reaches an error message or the log, because it can repeat a
//! receipt or what someone wrote. Only its HTTP status does.

mod ai;
mod http;
mod rates;

pub use crate::ai::{AnthropicModel, Effort, OpenAiCompatible};
pub use crate::rates::HttpRates;
