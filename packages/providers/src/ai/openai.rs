use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fairshare_core::ports::assistant::{
    Assistant, DraftExtract, DraftInput, Image, ReceiptExtract, ReceiptInput,
};
use fairshare_core::{DomainError, DomainResult};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ai::{TIMEOUT, answer, busy, declined, prompt};
use crate::http::{Unusable, body, client, refused};

const MAX_BODY: usize = 4 * 1024 * 1024;

/// Any server with the OpenAI chat completions API and JSON schema answers, such as Ollama, vLLM,
/// LM Studio, OpenRouter or LiteLLM.
pub struct OpenAiCompatible {
    client: Client,
    url: String,
    key: Option<String>,
    model: String,
}

impl OpenAiCompatible {
    /// `base` ends before `/chat/completions`, for example `http://localhost:11434/v1`.
    pub fn new(base: &str, key: Option<String>, model: String) -> DomainResult<Self> {
        Ok(Self {
            client: client()?,
            url: format!("{}/chat/completions", base.trim_end_matches('/')),
            key,
            model,
        })
    }

    async fn ask(
        &self,
        system: String,
        user: Value,
        name: &str,
        schema: Value,
    ) -> DomainResult<String> {
        let mut request = self.client.post(&self.url).timeout(TIMEOUT).json(&json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": name, "strict": true, "schema": schema},
            },
        }));
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let response = request.send().await.map_err(|error| {
            DomainError::internal("ai.openai.request.failed", error.without_url())
        })?;
        match response.status() {
            status if status.is_success() => {}
            StatusCode::TOO_MANY_REQUESTS => return Err(busy()),
            status => return Err(refused("ai.openai.request.refused", status)),
        }
        let body = body(response, MAX_BODY, "ai.openai.answer.unreadable").await?;
        content(&body)
    }
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}

fn content(body: &[u8]) -> DomainResult<String> {
    let unusable = |problem| DomainError::internal("ai.openai.answer.unusable", Unusable(problem));
    let completion: Completion =
        serde_json::from_slice(body).map_err(|_| unusable("not a chat completion"))?;
    let choice = completion.choices.into_iter().next();
    let message = choice.ok_or_else(|| unusable("no choices"))?.message;
    if message.refusal.is_some_and(|refusal| !refusal.is_empty()) {
        return Err(declined());
    }
    Ok(message.content.unwrap_or_default())
}

fn user(image: Option<&Image>, text: &str) -> Value {
    let Some(image) = image else {
        return json!(text);
    };
    let url = format!(
        "data:{};base64,{}",
        image.content_type,
        STANDARD.encode(&image.data)
    );
    json!([
        {"type": "image_url", "image_url": {"url": url}},
        {"type": "text", "text": text},
    ])
}

#[async_trait]
impl Assistant for OpenAiCompatible {
    async fn read_receipt(&self, input: ReceiptInput) -> DomainResult<ReceiptExtract> {
        let user = user(Some(&input.image), prompt::READ_RECEIPT);
        let schema = prompt::receipt_schema();
        let text = self.ask(prompt::receipt(&input), user, "receipt", schema);
        answer::receipt(&text.await?)
    }

    async fn draft_expense(&self, input: DraftInput) -> DomainResult<DraftExtract> {
        let user = user(input.image.as_ref(), prompt::words(&input));
        let schema = prompt::draft_schema();
        let text = self.ask(prompt::draft(&input), user, "expense_draft", schema);
        answer::draft(&text.await?)
    }
}
