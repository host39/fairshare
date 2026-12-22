use async_trait::async_trait;
use uuid::Uuid;

use crate::shared::errors::DomainResult;

/// The AI provider. It only reads and suggests; the domain checks every answer.
#[async_trait]
pub trait Assistant: Send + Sync {
    async fn read_receipt(&self, input: ReceiptInput) -> DomainResult<ReceiptExtract>;
    async fn draft_expense(&self, input: DraftInput) -> DomainResult<DraftExtract>;
}

#[derive(Clone, Debug)]
pub struct Image {
    pub data: Vec<u8>,
    pub content_type: &'static str,
}

#[derive(Clone, Debug)]
pub struct ReceiptInput {
    pub image: Image,
    /// The currency amounts are probably in.
    pub currency: Option<&'static str>,
    pub categories: Vec<&'static str>,
}

/// What the provider read. Amounts are decimal text such as `12.50`, so no float carries money.
#[derive(Clone, Debug, Default)]
pub struct ReceiptExtract {
    pub merchant: String,
    pub date: String,
    pub currency: String,
    pub category: String,
    pub items: Vec<ExtractItem>,
    pub subtotal: String,
    pub tax: String,
    pub tip: String,
    pub total: String,
}

#[derive(Clone, Debug, Default)]
pub struct ExtractItem {
    pub name: String,
    pub quantity: u32,
    pub amount: String,
}

/// Everything the provider needs to turn someone's words, with or without a receipt, into a draft.
#[derive(Clone, Debug)]
pub struct DraftInput {
    pub text: String,
    pub today: String,
    pub currency: &'static str,
    pub me: Candidate,
    pub people: Vec<Candidate>,
    pub groups: Vec<GroupOption>,
    /// The group the person picked.
    pub group: Option<Uuid>,
    pub categories: Vec<&'static str>,
    pub image: Option<Image>,
}

/// Someone the provider may name by id.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct GroupOption {
    pub id: Uuid,
    pub name: String,
    pub currency: &'static str,
    pub members: Vec<Uuid>,
}

/// The provider's reading. Ids are checked against [`DraftInput`].
#[derive(Clone, Debug, Default)]
pub struct DraftExtract {
    pub description: String,
    pub amount: String,
    pub currency: String,
    pub date: String,
    pub category: String,
    pub group_id: String,
    pub payer_id: String,
    pub participant_ids: Vec<String>,
    pub items: Vec<DraftItem>,
    pub tax: String,
    pub tip: String,
    pub unmatched: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DraftItem {
    pub name: String,
    pub amount: String,
    pub participant_ids: Vec<String>,
}
