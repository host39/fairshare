use jiff::civil::Date;

use crate::domains::expense::{self, DEFAULT_CATEGORY, MAX_TOTAL, PAYMENT_CATEGORY, built_in};
use crate::ports::assistant::ReceiptExtract;
use crate::shared::money;

/// A receipt in minor units. Its items, tax and tip always add up to its total.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scan {
    pub merchant: String,
    pub date: Option<Date>,
    pub currency: &'static str,
    pub category: &'static str,
    pub items: Vec<ScanItem>,
    pub subtotal: i64,
    pub tax: i64,
    pub tip: i64,
    pub total: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanItem {
    pub name: String,
    pub quantity: u32,
    pub amount: i64,
}

impl Scan {
    /// Checks what the provider read. `fallback` is the currency when it named none we know.
    pub fn new(extract: ReceiptExtract, fallback: &str) -> Self {
        let currency = money::lookup(&extract.currency)
            .or_else(|| money::lookup(fallback))
            .map_or(("USD", 2), |currency| (currency.code, currency.exponent));
        // Text that is no amount, or a negative one, reads as zero.
        let amount =
            |text: &str| expense::minor_units(text, currency.1).map_or(0, |amount| amount.max(0));
        let items: Vec<ScanItem> = extract
            .items
            .iter()
            .map(|item| ScanItem {
                name: item.name.trim().to_owned(),
                quantity: item.quantity.max(1),
                amount: amount(&item.amount),
            })
            .filter(|item| item.amount > 0)
            .collect();
        let sum: i64 = items.iter().map(|item| item.amount).sum();
        let or = |value: i64, default: i64| if value == 0 { default } else { value };
        let (tax, tip) = (amount(&extract.tax), amount(&extract.tip));
        let subtotal = or(amount(&extract.subtotal), sum);
        let mut scan = Self {
            merchant: extract.merchant.trim().to_owned(),
            date: expense::parse_date(&extract.date),
            currency: currency.0,
            category: suggested(&extract.category),
            items,
            subtotal,
            tax,
            tip,
            total: or(amount(&extract.total), subtotal + tax + tip),
        };
        scan.balance(sum);
        scan
    }

    /// Fits the lines to the printed total when they can reach it, and the total to the lines
    /// otherwise.
    fn balance(&mut self, sum: i64) {
        if self.items.is_empty() {
            return;
        }
        let amounts: Vec<i64> = self.items.iter().map(|item| item.amount).collect();
        if let Some((amounts, tax)) = reconcile(&amounts, self.tip, self.total) {
            for (item, amount) in self.items.iter_mut().zip(amounts) {
                item.amount = amount;
            }
            self.tax = tax;
        } else {
            self.total = sum + self.tax + self.tip;
        }
    }
}

/// The built-in category a provider named, or the default for one that does not exist.
pub(crate) fn suggested(category: &str) -> &'static str {
    built_in(category)
        .map(|category| category.id)
        .filter(|id| *id != PAYMENT_CATEGORY)
        .unwrap_or(DEFAULT_CATEGORY)
}

/// Fits the amounts of items and a tip to the printed total, and returns the amounts and the tax.
///
/// Receipts often leave out discounts and rounding, so what remains after items and tip is tax,
/// and a negative remainder lowers the items in proportion to their price. Each keeps at least
/// one minor unit, so it can still be given to someone. `None` when the items cannot reach the
/// total.
///
/// Only the server reads receipts, so the apps have no counterpart.
pub fn reconcile(items: &[i64], tip: i64, total: i64) -> Option<(Vec<i64>, i64)> {
    let sum = items.iter().try_fold(0_i64, |sum, amount| {
        let sum = sum.checked_add(*amount)?;
        (*amount > 0 && sum <= MAX_TOTAL).then_some(sum)
    })?;
    if items.is_empty() || total <= 0 || tip < 0 {
        return None;
    }
    let tax = total - sum - tip;
    if tax >= 0 {
        return Some((items.to_vec(), tax));
    }
    // Weighted by what each item can give, so every share fits.
    let room: Vec<i128> = items.iter().map(|amount| i128::from(amount - 1)).collect();
    if i128::from(-tax) > room.iter().sum() {
        return None;
    }
    let discounts = money::allocate(tax, &room)?;
    let amounts = items.iter().zip(discounts).map(|(item, part)| item + part);
    Some((amounts.collect(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::assistant::ExtractItem;

    #[test]
    fn reaches_the_printed_total() {
        assert_eq!(
            reconcile(&[500, 700], 100, 1400),
            Some((vec![500, 700], 100))
        );
        assert_eq!(reconcile(&[500, 700], 0, 1100), Some((vec![458, 642], 0)));
        assert_eq!(reconcile(&[1, 1, 100], 0, 3), Some((vec![1, 1, 1], 0)));
        assert_eq!(reconcile(&[1, 1, 100], 0, 2), None);
        for (items, tip, total) in [
            (&[][..], 0, 100),
            (&[0], 0, 100),
            (&[-5], 0, 100),
            (&[100], -1, 100),
            (&[100], 0, 0),
            (&[MAX_TOTAL, 1], 0, 100),
        ] {
            assert_eq!(reconcile(items, tip, total), None, "{items:?}");
        }
    }

    #[test]
    fn checks_what_was_read() {
        let item = |name: &str, amount: &str| ExtractItem {
            name: name.to_owned(),
            quantity: 0,
            amount: amount.to_owned(),
        };
        let extract = ReceiptExtract {
            merchant: " Cafe ".to_owned(),
            date: "2026-13-01".to_owned(),
            currency: "???".to_owned(),
            category: "payment".to_owned(),
            items: vec![item(" Tea ", "3.00"), item("Free", "0"), item("Bad", "x")],
            tax: "-1".to_owned(),
            tip: "0.50".to_owned(),
            total: "4".to_owned(),
            ..ReceiptExtract::default()
        };
        let scan = Scan::new(extract.clone(), "EUR");
        assert_eq!(
            (scan.merchant.as_str(), scan.date, scan.currency),
            ("Cafe", None, "EUR")
        );
        assert_eq!(scan.category, DEFAULT_CATEGORY);
        assert_eq!(scan.items.len(), 1);
        assert_eq!((scan.items[0].quantity, scan.items[0].amount), (1, 300));
        assert_eq!(
            (scan.subtotal, scan.tax, scan.tip, scan.total),
            (300, 50, 50, 400)
        );

        let unreachable = Scan::new(
            ReceiptExtract {
                total: "0.01".to_owned(),
                ..extract
            },
            "EUR",
        );
        assert_eq!(unreachable.total, 350);
    }
}
