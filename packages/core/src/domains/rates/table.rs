use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use jiff::Timestamp;

use crate::shared::money;

/// Decimals a rate keeps. The rates of every supported currency need far fewer.
const PLACES: usize = 12;
const SCALE: i128 = 1_000_000_000_000;

/// How many units of a currency buy one unit of the table's base.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rate(i128);

impl Rate {
    const ONE: Self = Self(SCALE);
    /// Every supported currency is within a factor of a million of every other, so a provider's
    /// value outside this range is a mistake.
    const RANGE: std::ops::RangeInclusive<i128> = SCALE / 1_000_000_000..=SCALE * 1_000_000_000;
}

impl FromStr for Rate {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let refuse = || text.to_owned();
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty() || whole.len() > PLACES || !digits(whole) || !digits(fraction) {
            return Err(refuse());
        }
        let fraction = fraction.get(..PLACES).unwrap_or(fraction);
        let value = format!("{whole}{fraction:0<PLACES$}")
            .parse()
            .map_err(|_| refuse())?;
        if Self::RANGE.contains(&value) {
            Ok(Self(value))
        } else {
            Err(refuse())
        }
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{:0PLACES$}", self.0 / SCALE, self.0 % SCALE)
    }
}

/// The rates of one day.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RateTable {
    pub base: &'static str,
    pub published: Timestamp,
    pub fetched: Timestamp,
    pub rates: BTreeMap<&'static str, Rate>,
}

impl RateTable {
    /// Keeps the supported currencies with a usable rate. `None` when there are none, or the
    /// base is not supported.
    pub fn new<'a>(
        base: &str,
        rates: impl IntoIterator<Item = (&'a str, &'a str)>,
        published: Option<Timestamp>,
        fetched: Timestamp,
    ) -> Option<Self> {
        let base = money::lookup(base)?.code;
        let mut table: BTreeMap<&'static str, Rate> = rates
            .into_iter()
            .filter_map(|(code, rate)| Some((money::lookup(code)?.code, rate.parse().ok()?)))
            .collect();
        table.insert(base, Rate::ONE);
        (table.len() > 1).then_some(Self {
            base,
            published: published.unwrap_or(fetched),
            fetched,
            rates: table,
        })
    }

    pub fn has(&self, code: &str) -> bool {
        self.rates.contains_key(code)
    }

    /// `amount` minor units of `from` in minor units of `to`, rounded half away from zero.
    /// `None` when a rate is missing or the numbers are too large.
    pub fn convert(&self, amount: i64, from: &str, to: &str) -> Option<i64> {
        let (source, target) = (money::lookup(from)?, money::lookup(to)?);
        if source.code == target.code {
            return Some(amount);
        }
        let above = i128::from(amount)
            .checked_mul(self.rates.get(target.code)?.0)?
            .checked_mul(10_i128.pow(target.exponent))?;
        let below = self
            .rates
            .get(source.code)?
            .0
            .checked_mul(10_i128.pow(source.exponent))?;
        i64::try_from(divide(above, below)).ok()
    }

    /// How much one unit of `from` buys in `to`, with four decimals.
    pub fn unit(&self, from: &str, to: &str) -> Option<String> {
        let value = divide(self.rates.get(to)?.0 * 10_000, self.rates.get(from)?.0);
        Some(format!("{}.{:04}", value / 10_000, value % 10_000))
    }
}

/// `above / below`, rounded half away from zero. `below` is positive.
fn divide(above: i128, below: i128) -> i128 {
    let up = i128::from(above.abs() % below * 2 >= below);
    (above.abs() / below + up) * above.signum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_usable_rates() -> Result<(), String> {
        let rates = [
            ("EUR", "0.912"),
            ("XXX", "2"),
            ("GBP", "0"),
            ("INR", "-3"),
            ("JPY", "1/2"),
            ("CHF", "99999999999"),
            ("usd", "7"),
        ];
        let now = Timestamp::UNIX_EPOCH;
        let table = RateTable::new("USD", rates, None, now).ok_or("no table")?;
        assert_eq!(
            table.rates.keys().copied().collect::<Vec<_>>(),
            ["EUR", "USD"]
        );
        assert_eq!(table.rates["USD"], Rate::ONE);
        assert_eq!(table.unit("EUR", "USD").as_deref(), Some("1.0965"));
        assert_eq!(
            table.rates["EUR"].to_string().parse(),
            Ok(table.rates["EUR"])
        );
        assert_eq!(RateTable::new("USD", [("XXX", "2")], None, now), None);
        assert_eq!(RateTable::new("XXX", rates, None, now), None);
        assert_eq!(table.convert(i64::MAX, "EUR", "USD"), None);
        Ok(())
    }
}
