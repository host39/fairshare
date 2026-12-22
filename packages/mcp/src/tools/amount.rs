use fairshare_contracts::Balance;
use fairshare_core::shared::money::{Currency, Decimal, lookup, plain};

use crate::api::ToolError;

/// The scale [`Decimal::scaled`] answers in.
const SCALE: i128 = 10_000;

pub fn currency(code: &str) -> Result<&'static Currency, ToolError> {
    lookup(&code.trim().to_ascii_uppercase())
        .ok_or_else(|| ToolError::Invalid(format!("Unsupported currency {code:?}.")))
}

/// Turns a decimal such as `12.50` into minor units. Nothing is rounded, so a slip is reported
/// instead of booked.
pub fn minor(amount: &str, currency: &Currency) -> Result<i64, ToolError> {
    let value = decimal(amount)?.scaled() * 10_i128.pow(currency.exponent);
    if value % SCALE != 0 {
        return Err(ToolError::Invalid(format!(
            "The amount {amount:?} has more decimals than {} allows.",
            currency.code
        )));
    }
    i64::try_from(value / SCALE)
        .map_err(|_| ToolError::Invalid(format!("The amount {amount:?} is too large.")))
}

/// Reads a plain decimal without a sign: nothing an assistant sends here is negative.
pub fn decimal(text: &str) -> Result<Decimal, ToolError> {
    let text = text.trim();
    let unsigned = !text.starts_with(['+', '-']);
    unsigned
        .then(|| Decimal::parse(text))
        .flatten()
        .ok_or_else(|| {
            ToolError::Invalid(format!("{text:?} is not a decimal number such as 12.50."))
        })
}

/// An amount for the assistant, for example `12.50 USD`.
pub fn format(amount: i64, code: &str) -> String {
    if lookup(code).is_none() {
        // A newer server may know a currency this program does not.
        return format!("{amount} {code} (minor units)");
    }
    format!("{} {code}", plain(amount, code))
}

pub fn balances(balances: &[Balance]) -> String {
    if balances.is_empty() {
        return "settled up".to_owned();
    }
    let parts: Vec<String> = balances
        .iter()
        .map(|balance| format(balance.amount, &balance.currency))
        .collect();
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_amounts_exactly() {
        for (text, code, expected) in [
            ("12.50", "USD", 1250),
            (" 12.5 ", "usd", 1250),
            (".5", "USD", 50),
            ("900", "JPY", 900),
            ("900.00", "JPY", 900),
            ("1.234", "KWD", 1234),
        ] {
            let currency = currency(code).expect("currency");
            assert_eq!(minor(text, currency).expect(text), expected, "{text}");
        }
        for (text, code) in [
            ("3.555", "USD"),
            ("0.5", "JPY"),
            ("1e3", "USD"),
            ("1/2", "USD"),
            ("-5", "USD"),
            ("+5", "USD"),
            ("1,000", "USD"),
            ("", "USD"),
        ] {
            let currency = currency(code).expect("currency");
            assert!(minor(text, currency).is_err(), "{text}");
        }
        assert!(currency("XXX").is_err());
    }

    #[test]
    fn writes_amounts() {
        for (amount, code, text) in [
            (-1250, "USD", "-12.50 USD"),
            (0, "USD", "0.00 USD"),
            (100, "JPY", "100 JPY"),
            (1234, "KWD", "1.234 KWD"),
            (5, "XXX", "5 XXX (minor units)"),
        ] {
            assert_eq!(format(amount, code), text);
        }
        assert_eq!(balances(&[]), "settled up");
    }
}
