use crate::domains::expense::{self, MAX_TOTAL};
use crate::domains::rates::RateTable;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;

/// Reads the provider's amounts, written in one currency, in minor units of another. The rates are
/// applied here, line by line, rather than trusting the model's arithmetic.
pub struct Converter<'a> {
    source: &'static str,
    target: &'static str,
    exponent: u32,
    /// `None` when both currencies are the same.
    rates: Option<&'a RateTable>,
}

impl<'a> Converter<'a> {
    /// `read` is the currency the provider named. One we do not know counts as `target`.
    pub fn new(
        read: &str,
        target: &'static str,
        rates: Option<&'a RateTable>,
    ) -> DomainResult<Self> {
        let source = money::lookup(read).or_else(|| money::lookup(target));
        let (source, exponent) =
            source.map_or((target, 2), |currency| (currency.code, currency.exponent));
        let mut converter = Self {
            source,
            target,
            exponent,
            rates: None,
        };
        if source != target {
            let usable = rates.filter(|rates| rates.has(source) && rates.has(target));
            converter.rates = Some(usable.ok_or_else(|| {
                DomainError::unavailable(
                    format!(
                        "These amounts are in {source}, and exchange rates are not available right now to convert them to {target}. Try again later, or enter the expense yourself."
                    ),
                    "RATES_UNAVAILABLE",
                )
            })?);
        }
        Ok(converter)
    }

    /// Text that is no amount, or a negative one, reads as zero, so it can be left out. One that
    /// is too large once converted is refused.
    pub fn amount(&self, text: &str) -> DomainResult<i64> {
        let amount = expense::minor_units(text, self.exponent).map_or(0, |amount| amount.max(0));
        let Some(rates) = self.rates else {
            return Ok(amount);
        };
        rates
            .convert(amount, self.source, self.target)
            .filter(|amount| *amount <= MAX_TOTAL)
            .ok_or_else(|| {
                DomainError::validation(format!(
                    "These amounts are too large for one expense once converted to {}.",
                    self.target
                ))
            })
    }

    /// Explains a conversion, with the total as the receipt had it.
    pub fn note(&self, total: &str) -> Option<String> {
        let rates = self.rates?;
        let (source, target) = (self.source, self.target);
        let rate = rates.unit(source, target)?;
        let day = rates.published.strftime("%-d %b %Y");
        let original = expense::minor_units(total, self.exponent)
            .filter(|amount| *amount > 0)
            .map(|amount| format!("; the receipt total was {}", money::format(amount, source)))
            .unwrap_or_default();
        Some(format!(
            "Converted from {source} to {target} at 1 {source} = {rate} {target} (rates of {day}){original}."
        ))
    }
}
