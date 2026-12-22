//! `Assistant` with Claude, or with any server that speaks the OpenAI chat completions API.

mod answer;
mod claude;
mod openai;
mod prompt;
#[cfg(test)]
mod tests;

use std::time::Duration;

use fairshare_core::DomainError;

pub use crate::ai::claude::{AnthropicModel, Effort};
pub use crate::ai::openai::OpenAiCompatible;

/// The longest a scan or draft waits for the model, retries included.
const TIMEOUT: Duration = Duration::from_secs(3 * 60);

fn busy() -> DomainError {
    DomainError::rate_limited("The AI provider is busy. Try again in a minute.")
}

fn declined() -> DomainError {
    DomainError::invalid("file", "The AI model declined to read this input.")
}
