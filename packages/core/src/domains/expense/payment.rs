use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::expense::category::PAYMENT_CATEGORY;
use crate::domains::expense::split::{ExpenseInput, Normalized, Payer, SplitInput, normalize};
use crate::shared::errors::{DomainError, DomainResult};

/// Money that changed hands.
#[derive(Clone, Debug, Default)]
pub struct PaymentInput {
    pub id: Option<Uuid>,
    pub group: Option<Uuid>,
    pub from: Uuid,
    pub to: Uuid,
    pub amount: i64,
    pub currency: String,
    pub date: String,
    pub notes: String,
}

/// Checks a payment: one person pays another, and nobody else takes part. Recording and editing
/// one both go through here.
pub fn payment(input: PaymentInput, today: Date) -> DomainResult<Normalized> {
    if input.from == input.to || input.from.is_nil() || input.to.is_nil() {
        return Err(DomainError::invalid(
            "toUserId",
            "Choose two different people.",
        ));
    }
    let content = ExpenseInput {
        description: "Payment".to_owned(),
        currency: input.currency,
        total: input.amount,
        date: input.date,
        notes: input.notes,
        method: "exact".to_owned(),
        payers: vec![Payer {
            person: input.from,
            amount: input.amount,
        }],
        splits: vec![SplitInput {
            person: input.to,
            value: input.amount.to_string(),
        }],
        ..ExpenseInput::default()
    };
    let mut content = normalize(content, today).map_err(|error| match &error {
        DomainError::Validation {
            field: Some(field), ..
        } if field == "total" => error.with_field("amount"),
        _ => error,
    })?;
    PAYMENT_CATEGORY.clone_into(&mut content.category);
    Ok(content)
}

/// Reads an edit of a payment, sent like any expense: still one payer who pays the whole amount
/// to one recipient.
pub fn repayment(input: ExpenseInput) -> DomainResult<PaymentInput> {
    let ([payer], [split]) = (&input.payers[..], &input.splits[..]) else {
        return Err(DomainError::invalid(
            "splits",
            "A payment goes from one person to one other person.",
        ));
    };
    if payer.amount != input.total {
        return Err(DomainError::invalid(
            "payers",
            "Paid amounts must add up to the total.",
        ));
    }
    Ok(PaymentInput {
        id: None,
        group: input.group,
        from: payer.person,
        to: split.person,
        amount: input.total,
        currency: input.currency,
        date: input.date,
        notes: input.notes,
    })
}
