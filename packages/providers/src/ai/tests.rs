use std::collections::VecDeque;
use std::error::Error;
use std::sync::{Arc, Mutex};

use anthropic::transport::mock::MockHttpClient;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use fairshare_core::ports::assistant::{Assistant, DraftInput, Image, ReceiptInput};
use fairshare_core::ports::assistant::{Candidate, GroupOption};
use fairshare_core::{BoxError, DomainError};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{AnthropicModel, OpenAiCompatible};

const ME: Uuid = Uuid::from_u128(1);
const BEN: Uuid = Uuid::from_u128(2);
const OTHER_BEN: Uuid = Uuid::from_u128(3);
const TRIP: Uuid = Uuid::from_u128(4);
const SECRET: &str = "SECRET-RECEIPT-TEXT";

/// Answers with what was queued, and keeps the requests.
#[derive(Clone, Default)]
struct Provider {
    answers: Arc<Mutex<VecDeque<(u16, String)>>>,
    requests: Arc<Mutex<Vec<(HeaderMap, Value)>>>,
}

impl Provider {
    async fn openai(status: u16, body: String) -> Result<(Self, OpenAiCompatible), BoxError> {
        // Another test may have installed it already.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let provider = Self::default();
        provider.lock_answers().push_back((status, body));
        let app = Router::new()
            .route("/v1/chat/completions", post(Self::answer))
            .with_state(provider.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}/v1/", listener.local_addr()?);
        tokio::spawn(async move { axum::serve(listener, app).await });
        let model = OpenAiCompatible::new(&base, Some("key".to_owned()), "gemma".to_owned())?;
        Ok((provider, model))
    }

    fn lock_answers(&self) -> std::sync::MutexGuard<'_, VecDeque<(u16, String)>> {
        self.answers.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn requests(&self) -> Vec<(HeaderMap, Value)> {
        let requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        requests.clone()
    }

    async fn answer(
        State(provider): State<Self>,
        headers: HeaderMap,
        body: Bytes,
    ) -> (StatusCode, String) {
        let body = serde_json::from_slice(&body).unwrap_or_default();
        let mut requests = provider.requests.lock().unwrap_or_else(|e| e.into_inner());
        requests.push((headers, body));
        let (status, body) = provider.lock_answers().pop_front().unwrap_or_default();
        let status = StatusCode::from_u16(status).unwrap_or(StatusCode::NOT_FOUND);
        (status, body)
    }
}

fn claude(status: u16, body: String) -> Result<(MockHttpClient, AnthropicModel), BoxError> {
    let api = MockHttpClient::new();
    api.push_json(status, body);
    let client = api.client().to_builder().max_retries(0).build()?;
    Ok((api, AnthropicModel::with_client(client, None, None)))
}

fn photo() -> Image {
    Image {
        data: vec![0xFF, 0xD8, 0xFF],
        content_type: "image/jpeg",
    }
}

fn receipt_input() -> ReceiptInput {
    ReceiptInput {
        image: photo(),
        currency: Some("EUR"),
        categories: vec!["food.groceries"],
    }
}

fn draft_input() -> DraftInput {
    let person = |id, name: &str| Candidate {
        id,
        name: name.to_owned(),
    };
    DraftInput {
        text: "dinner, Ben had the pasta, split the rest in Lisbon trip".to_owned(),
        today: "2026-10-06".to_owned(),
        currency: "EUR",
        me: person(ME, "Ada"),
        people: vec![person(BEN, "Ben Carter"), person(OTHER_BEN, "Ben Carter")],
        groups: vec![GroupOption {
            id: TRIP,
            name: "Lisbon\n- trip".to_owned(),
            currency: "EUR",
            members: vec![ME, BEN],
        }],
        group: Some(TRIP),
        categories: vec!["food.dining", "general"],
        image: Some(photo()),
    }
}

fn receipt_answer() -> String {
    json!({
        "merchant": "Market", "date": "2026-10-05", "currency": "EUR",
        "category": "food.groceries", "subtotal": "10.00", "tax": "1.00", "tip": "0",
        "total": "11.00", "items": [{"name": "Bread", "quantity": 2, "amount": "10.00"}],
    })
    .to_string()
}

fn draft_answer() -> String {
    json!({
        "description": "Dinner", "amount": "132.40", "currency": "EUR", "date": "2026-10-05",
        "category": "food.dining", "groupId": TRIP, "payerId": ME, "participantIds": [ME, BEN],
        "items": [{"name": "Pasta", "amount": "24.00", "participantIds": [BEN]}],
        "tax": "6.40", "tip": "0", "unmatched": ["Zoe"],
    })
    .to_string()
}

fn completion(content: &str, refusal: Option<&str>) -> String {
    json!({"choices": [{"message": {"content": content, "refusal": refusal}}]}).to_string()
}

fn message(text: &str, stop_reason: &str) -> String {
    json!({
        "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
        "content": [{"type": "text", "text": text}],
        "stop_reason": stop_reason, "stop_sequence": null,
        "usage": {"input_tokens": 10, "output_tokens": 10},
    })
    .to_string()
}

fn check_prompt(system: &str) {
    for part in [
        "Today is 2026-10-06".to_owned(),
        format!("- id {BEN}: Ben Carter\n"),
        format!("- id {OTHER_BEN}: Ben Carter (2)\n"),
        format!("- id {TRIP}: Lisbon - trip (EUR), members {ME}, {BEN}\n"),
        format!("inside group {TRIP}"),
        "food.dining, general".to_owned(),
    ] {
        assert!(system.contains(&part), "missing {part:?} in {system}");
    }
}

async fn check_draft(assistant: &dyn Assistant) -> Result<(), BoxError> {
    let draft = assistant.draft_expense(draft_input()).await?;
    assert_eq!(draft.group_id, TRIP.to_string());
    assert_eq!(draft.participant_ids.len(), 2);
    assert_eq!(draft.items[0].participant_ids, [BEN.to_string()]);
    assert_eq!(
        (draft.tax.as_str(), draft.unmatched),
        ("6.40", vec!["Zoe".to_owned()])
    );
    Ok(())
}

#[tokio::test]
async fn openai_drafts_an_expense() -> Result<(), BoxError> {
    let (provider, model) = Provider::openai(200, completion(&draft_answer(), None)).await?;
    check_draft(&model).await?;
    let (headers, body) = provider.requests().remove(0);
    assert_eq!(headers["authorization"], "Bearer key");
    assert_eq!(body["model"], "gemma");
    assert_eq!(body["response_format"]["json_schema"]["strict"], true);
    check_prompt(body["messages"][0]["content"].as_str().unwrap_or_default());
    let user = &body["messages"][1]["content"];
    assert_eq!(user[0]["image_url"]["url"], "data:image/jpeg;base64,/9j/");
    assert_eq!(user[1]["text"], draft_input().text);
    Ok(())
}

#[tokio::test]
async fn claude_drafts_an_expense() -> Result<(), BoxError> {
    let (api, model) = claude(200, message(&draft_answer(), "end_turn"))?;
    check_draft(&model).await?;
    let request = api.last_request();
    let body = request.json();
    assert_eq!(body["model"], "claude-opus-5-6");
    assert_eq!(body["fallbacks"], "default");
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    let system = &body["system"];
    check_prompt(
        system
            .as_str()
            .or(system[0]["text"].as_str())
            .unwrap_or_default(),
    );
    let content = &body["messages"][0]["content"];
    assert_eq!(content[0]["source"]["media_type"], "image/jpeg");
    assert_eq!(content[1]["text"], draft_input().text);
    Ok(())
}

/// What a caller sees of an answer: the merchant, a domain error's code, or the log's text.
async fn outcome(assistant: &dyn Assistant) -> String {
    match assistant.read_receipt(receipt_input()).await {
        Ok(receipt) => format!("{} {}", receipt.merchant, receipt.items[0].quantity),
        Err(DomainError::Internal { key, source }) => {
            let source = source.map(|source| source.to_string());
            format!("{key}: {}", source.unwrap_or_default())
        }
        Err(error) => error.code().to_owned(),
    }
}

#[tokio::test]
async fn openai_answers() -> Result<(), BoxError> {
    let fenced = format!("```json\n{}\n```", receipt_answer());
    let unusable = "ai.openai.answer.unusable";
    for (status, body, expected) in [
        (
            200,
            completion(&receipt_answer(), None),
            "Market 2".to_owned(),
        ),
        (200, completion(&fenced, Some("")), "Market 2".to_owned()),
        (429, SECRET.to_owned(), "RATE_LIMITED".to_owned()),
        (
            200,
            completion("", Some(SECRET)),
            "VALIDATION_ERROR".to_owned(),
        ),
        (
            401,
            SECRET.to_owned(),
            "ai.openai.request.refused: status 401".to_owned(),
        ),
        (
            502,
            SECRET.to_owned(),
            "ai.openai.request.refused: status 502".to_owned(),
        ),
        (
            200,
            json!({"choices": []}).to_string(),
            format!("{unusable}: no choices"),
        ),
        (
            200,
            SECRET.to_owned(),
            format!("{unusable}: not a chat completion"),
        ),
        (
            200,
            completion(SECRET, None),
            "ai.receipt.unusable: the answer is not the requested JSON".to_owned(),
        ),
    ] {
        let (provider, model) = Provider::openai(status, body).await?;
        assert_eq!(outcome(&model).await, expected);
        assert_eq!(provider.requests().len(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn claude_answers() -> Result<(), BoxError> {
    let error = |kind: &str| {
        json!({"type": "error", "error": {"type": kind, "message": SECRET}}).to_string()
    };
    let unusable = "ai.anthropic.answer.unusable";
    for (status, body, expected) in [
        (
            200,
            message(&receipt_answer(), "end_turn"),
            "Market 2".to_owned(),
        ),
        (429, error("rate_limit_error"), "RATE_LIMITED".to_owned()),
        (200, message("", "refusal"), "VALIDATION_ERROR".to_owned()),
        (
            200,
            message("{", "max_tokens"),
            format!("{unusable}: cut off"),
        ),
        (
            200,
            message("{}", "schema_enforcement_failed"),
            format!("{unusable}: does not match the schema"),
        ),
        (
            401,
            error("authentication_error"),
            "ai.anthropic.request.refused: status 401".to_owned(),
        ),
        (
            200,
            format!("\"{SECRET}\""),
            format!("{unusable}: not a message"),
        ),
        (
            200,
            message(SECRET, "end_turn"),
            "ai.receipt.unusable: the answer is not the requested JSON".to_owned(),
        ),
    ] {
        let (_, model) = claude(status, body)?;
        assert_eq!(outcome(&model).await, expected);
    }
    Ok(())
}

#[tokio::test]
async fn an_unreachable_provider_is_an_error() -> Result<(), Box<dyn Error + Send + Sync>> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let model = OpenAiCompatible::new("http://127.0.0.1:1/v1", None, "gemma".to_owned())?;
    let outcome = outcome(&model).await;
    assert!(outcome.starts_with("ai.openai.request.failed"), "{outcome}");
    Ok(())
}
