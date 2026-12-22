use fairshare_core::ports::assistant::{DraftExtract, DraftItem, ExtractItem, ReceiptExtract};
use fairshare_core::{DomainError, DomainResult};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::http::Unusable;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Receipt {
    merchant: String,
    date: String,
    currency: String,
    category: String,
    subtotal: String,
    tax: String,
    tip: String,
    total: String,
    items: Vec<ReceiptItem>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ReceiptItem {
    name: String,
    quantity: i64,
    amount: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Draft {
    description: String,
    amount: String,
    currency: String,
    date: String,
    category: String,
    group_id: String,
    payer_id: String,
    participant_ids: Vec<String>,
    items: Vec<DraftLine>,
    tax: String,
    tip: String,
    unmatched: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DraftLine {
    name: String,
    amount: String,
    participant_ids: Vec<String>,
}

pub(super) fn receipt(text: &str) -> DomainResult<ReceiptExtract> {
    let answer: Receipt = read(text, "ai.receipt.unusable")?;
    let items = answer.items.into_iter().map(|item| ExtractItem {
        name: item.name,
        quantity: u32::try_from(item.quantity).unwrap_or_default(),
        amount: item.amount,
    });
    Ok(ReceiptExtract {
        merchant: answer.merchant,
        date: answer.date,
        currency: answer.currency,
        category: answer.category,
        items: items.collect(),
        subtotal: answer.subtotal,
        tax: answer.tax,
        tip: answer.tip,
        total: answer.total,
    })
}

pub(super) fn draft(text: &str) -> DomainResult<DraftExtract> {
    let answer: Draft = read(text, "ai.draft.unusable")?;
    let items = answer.items.into_iter().map(|item| DraftItem {
        name: item.name,
        amount: item.amount,
        participant_ids: item.participant_ids,
    });
    Ok(DraftExtract {
        description: answer.description,
        amount: answer.amount,
        currency: answer.currency,
        date: answer.date,
        category: answer.category,
        group_id: answer.group_id,
        payer_id: answer.payer_id,
        participant_ids: answer.participant_ids,
        items: items.collect(),
        tax: answer.tax,
        tip: answer.tip,
        unmatched: answer.unmatched,
    })
}

fn read<T: DeserializeOwned>(text: &str, key: &str) -> DomainResult<T> {
    // The parser's own message can quote the answer.
    serde_json::from_str(unfenced(text))
        .map_err(|_| DomainError::internal(key, Unusable("the answer is not the requested JSON")))
}

/// Some models wrap JSON in a Markdown fence.
fn unfenced(text: &str) -> &str {
    let text = text.trim();
    let Some(inner) = text.strip_prefix("```") else {
        return text;
    };
    let inner = inner.strip_prefix("json").unwrap_or(inner);
    inner.strip_suffix("```").unwrap_or(inner).trim()
}
