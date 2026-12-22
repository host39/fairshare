use std::collections::BTreeMap;

/// An amount in one currency.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Balance {
    pub currency: String,
    pub amount: i64,
}

/// Amounts per currency. Zero amounts never show.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Balances(BTreeMap<String, i64>);

impl Balances {
    pub fn add(&mut self, currency: &str, amount: i64) {
        *self.0.entry(currency.to_owned()).or_default() += amount;
    }

    pub fn merge(&mut self, other: &Self) {
        for (currency, amount) in &other.0 {
            self.add(currency, *amount);
        }
    }

    #[must_use]
    pub fn negated(&self) -> Self {
        Self(
            self.0
                .iter()
                .map(|(currency, amount)| (currency.clone(), -amount))
                .collect(),
        )
    }

    /// The amounts that are not zero, sorted by currency.
    pub fn list(&self) -> Vec<Balance> {
        self.iter()
            .map(|(currency, amount)| Balance {
                currency: currency.to_owned(),
                amount,
            })
            .collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, i64)> {
        self.0
            .iter()
            .filter(|(_, amount)| **amount != 0)
            .map(|(currency, amount)| (currency.as_str(), *amount))
    }

    pub fn is_settled(&self) -> bool {
        self.iter().next().is_none()
    }
}
