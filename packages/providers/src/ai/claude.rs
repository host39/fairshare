use std::str::FromStr;

use anthropic::types::beta::messages::{
    BetaContentBlock, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam,
    BetaImageBlockParam, BetaImageBlockParamSource, BetaJsonOutputFormat, BetaMessage,
    BetaMessageParam, BetaOutputConfig, BetaStopReason, MessageCreateParams,
};
use anthropic::{CallError, Client};
use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fairshare_core::ports::assistant::{
    Assistant, DraftExtract, DraftInput, Image, ReceiptExtract, ReceiptInput,
};
use fairshare_core::{DomainError, DomainResult};
use serde_json::Value;

use crate::ai::{TIMEOUT, answer, busy, declined, prompt};
use crate::http::{Refused, Unusable};

const DEFAULT_MODEL: &str = "claude-opus-5-6";
const MAX_TOKENS: i64 = 16_000;
/// Within [`TIMEOUT`], after a rate limit or a failure of the provider.
const RETRIES: u32 = 1;
/// Models whose refusals the API can hand to another model by itself.
const FALLBACK: [&str; 7] = [
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-opus-5-6",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-6",
    "claude-sonnet-5-5",
];

/// How much a Claude model thinks before it answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl FromStr for Effort {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "xhigh" => Ok(Self::XHigh),
            "max" => Ok(Self::Max),
            _ => Err("use low, medium, high, xhigh or max"),
        }
    }
}

impl From<Effort> for BetaEffortLevel {
    fn from(effort: Effort) -> Self {
        match effort {
            Effort::Low => Self::Low,
            Effort::Medium => Self::Medium,
            Effort::High => Self::High,
            Effort::XHigh => Self::XHigh,
            Effort::Max => Self::Max,
        }
    }
}

/// Claude through Anthropic's API.
pub struct AnthropicModel {
    client: Client,
    model: String,
    effort: Option<Effort>,
}

impl AnthropicModel {
    /// Without a `model`, the default one at medium effort. Other models get an effort only when
    /// one is given, because older ones refuse it.
    pub fn new(
        key: String,
        base: Option<&str>,
        model: Option<String>,
        effort: Option<Effort>,
    ) -> DomainResult<Self> {
        let mut builder = Client::builder()
            .api_key(key)
            .max_retries(RETRIES)
            .total_timeout(TIMEOUT);
        if let Some(base) = base {
            builder = builder.base_url(base);
        }
        let client = builder
            .build()
            .map_err(|error| DomainError::internal("ai.anthropic.config.invalid", error))?;
        Ok(Self::with_client(client, model, effort))
    }

    pub(super) fn with_client(
        client: Client,
        model: Option<String>,
        effort: Option<Effort>,
    ) -> Self {
        let model = model.unwrap_or_else(|| DEFAULT_MODEL.to_owned());
        let effort = effort.or((model == DEFAULT_MODEL).then_some(Effort::Medium));
        Self {
            client,
            model,
            effort,
        }
    }

    async fn ask(
        &self,
        system: String,
        image: Option<&Image>,
        words: &str,
        schema: Value,
    ) -> DomainResult<String> {
        let mut content = Vec::new();
        if let Some(image) = image {
            let source = BetaImageBlockParamSource::base64(
                STANDARD.encode(&image.data),
                anthropic::types::beta::messages::BetaBase64ImageSourceMediaType::from_raw(
                    image.content_type,
                ),
            );
            content.push(BetaContentBlockParam::from(BetaImageBlockParam::new(
                source,
            )));
        }
        content.push(BetaContentBlockParam::text(words));
        let mut output = BetaOutputConfig::new().format(BetaJsonOutputFormat::new(schema));
        if let Some(effort) = self.effort {
            output = output.effort(BetaEffortLevel::from(effort));
        }
        let turn = [BetaMessageParam::user(content)];
        let mut params = MessageCreateParams::new(self.model.as_str(), turn, MAX_TOKENS)
            .system(system)
            .output_config(output);
        if FALLBACK.contains(&self.model.as_str()) {
            params = params
                .add_beta("server-side-fallback-2026-07-01")
                .fallbacks(BetaFallbacksParam::Default);
        }
        let message = self.client.beta().messages().create(params).await;
        text(&message.map_err(failure)?)
    }
}

/// The SDK's own messages can quote the provider's answer, so only the status is kept.
fn failure(error: CallError) -> DomainError {
    match error {
        CallError::Api(error) if error.status().as_u16() == 429 => busy(),
        CallError::Api(error) => DomainError::internal(
            "ai.anthropic.request.refused",
            Refused(error.status().as_u16()),
        ),
        CallError::Timeout(error) => DomainError::internal("ai.anthropic.request.timeout", error),
        CallError::Connection(error) => DomainError::internal("ai.anthropic.request.failed", error),
        CallError::Request(error) => DomainError::internal("ai.anthropic.request.invalid", error),
        _ => unusable("not a message"),
    }
}

fn unusable(problem: &'static str) -> DomainError {
    DomainError::internal("ai.anthropic.answer.unusable", Unusable(problem))
}

fn text(message: &BetaMessage) -> DomainResult<String> {
    match message.stop_reason {
        Some(BetaStopReason::Refusal) => return Err(declined()),
        Some(BetaStopReason::MaxTokens) => return Err(unusable("cut off")),
        Some(BetaStopReason::SchemaEnforcementFailed) => {
            return Err(unusable("does not match the schema"));
        }
        _ => {}
    }
    let parts = message.content.iter().filter_map(|block| match block {
        BetaContentBlock::Text(block) => Some(block.text.as_str()),
        _ => None,
    });
    Ok(parts.collect())
}

#[async_trait]
impl Assistant for AnthropicModel {
    async fn read_receipt(&self, input: ReceiptInput) -> DomainResult<ReceiptExtract> {
        let system = prompt::receipt(&input);
        let schema = prompt::receipt_schema();
        let text = self.ask(system, Some(&input.image), prompt::READ_RECEIPT, schema);
        answer::receipt(&text.await?)
    }

    async fn draft_expense(&self, input: DraftInput) -> DomainResult<DraftExtract> {
        let system = prompt::draft(&input);
        let schema = prompt::draft_schema();
        let text = self.ask(system, input.image.as_ref(), prompt::words(&input), schema);
        answer::draft(&text.await?)
    }
}
