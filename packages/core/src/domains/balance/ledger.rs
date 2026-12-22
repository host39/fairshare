use std::cmp::Reverse;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::shared::money::Balances;

/// One person's part of a ledger entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub person: Uuid,
    pub paid: i64,
    pub owed: i64,
}

/// An expense or payment, reduced to what balances need.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub currency: String,
    pub shares: Vec<Position>,
}

/// `from` owes `to` an amount.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Debt {
    pub from: Uuid,
    pub to: Uuid,
    pub currency: String,
    pub amount: i64,
}

/// What each person paid minus what they owe. Positive means they get money back.
pub fn nets(entries: &[Entry]) -> BTreeMap<Uuid, Balances> {
    let mut nets = BTreeMap::<Uuid, Balances>::new();
    for entry in entries {
        for share in &entry.shares {
            nets.entry(share.person)
                .or_default()
                .add(&entry.currency, share.paid - share.owed);
        }
    }
    nets
}

/// The debts of `entries`: as few payments as practical when `simplified`, otherwise as they
/// arose between each two people.
pub fn debts(entries: &[Entry], simplified: bool) -> Vec<Debt> {
    if simplified {
        simplify(&nets(entries))
    } else {
        pairwise(entries)
    }
}

/// Who owes whom without simplification. In every entry each debtor owes the creditors in
/// proportion to what they fronted, and opposite debts between two people cancel out. The debts
/// of an entry add up to each person's net exactly, so they always agree with [`nets`].
pub fn pairwise(entries: &[Entry]) -> Vec<Debt> {
    let mut pairs = BTreeMap::<(Uuid, Uuid, &str), i64>::new();
    for entry in entries {
        let mut shares = entry.shares.clone();
        shares.sort_by_key(|share| share.person);
        let side = |sign: i64| -> Vec<(Uuid, i64)> {
            shares
                .iter()
                .map(|share| (share.person, (share.paid - share.owed) * sign))
                .filter(|(_, net)| *net > 0)
                .collect()
        };
        let (creditors, debtors) = (side(1), side(-1));
        for (debtor, creditor, amount) in spread(&debtors, &creditors) {
            // Each pair is kept once, positive when the lower id owes.
            if debtor < creditor {
                *pairs
                    .entry((debtor, creditor, &entry.currency))
                    .or_default() += amount;
            } else {
                *pairs
                    .entry((creditor, debtor, &entry.currency))
                    .or_default() -= amount;
            }
        }
    }
    let debts = pairs.into_iter().filter(|(_, amount)| *amount != 0).map(
        |((low, high, currency), amount)| {
            let (from, to) = if amount > 0 { (low, high) } else { (high, low) };
            Debt {
                from,
                to,
                currency: currency.to_owned(),
                amount: amount.abs(),
            }
        },
    );
    sorted(debts.collect())
}

/// Splits what debtors owe among creditors in proportion to what each is owed. Both sides add up
/// to the same total. Every cell starts at the floor of its exact share, and the units left over
/// go to the first cells whose debtor and creditor both still need them.
fn spread(debtors: &[(Uuid, i64)], creditors: &[(Uuid, i64)]) -> Vec<(Uuid, Uuid, i64)> {
    let total: i128 = creditors
        .iter()
        .map(|(_, amount)| i128::from(*amount))
        .sum();
    let mut owing: Vec<i64> = debtors.iter().map(|(_, amount)| *amount).collect();
    let mut owed: Vec<i64> = creditors.iter().map(|(_, amount)| *amount).collect();
    let mut cells = Vec::with_capacity(debtors.len() * creditors.len());
    for (row, (debtor, debt)) in debtors.iter().enumerate() {
        for (column, (creditor, credit)) in creditors.iter().enumerate() {
            let exact = i128::from(*debt) * i128::from(*credit) / total;
            // At most `debt`, so it fits.
            let amount = i64::try_from(exact).unwrap_or(*debt);
            owing[row] -= amount;
            owed[column] -= amount;
            cells.push((*debtor, *creditor, amount));
        }
    }
    let (mut row, mut column) = (0, 0);
    while row < debtors.len() && column < creditors.len() {
        let left = owing[row].min(owed[column]);
        cells[row * creditors.len() + column].2 += left;
        owing[row] -= left;
        owed[column] -= left;
        if owing[row] == 0 {
            row += 1;
        }
        if owed[column] == 0 {
            column += 1;
        }
    }
    cells
}

/// A short list of payments that settles `nets`: per currency, whoever owes the most pays whoever
/// is owed the most, again and again. Each payment settles at least one of the two.
pub fn simplify(nets: &BTreeMap<Uuid, Balances>) -> Vec<Debt> {
    let mut currencies = BTreeMap::<&str, (Vec<(Uuid, i64)>, Vec<(Uuid, i64)>)>::new();
    for (person, balances) in nets {
        for (currency, amount) in balances.iter() {
            let (creditors, debtors) = currencies.entry(currency).or_default();
            if amount > 0 {
                creditors.push((*person, amount));
            } else {
                debtors.push((*person, -amount));
            }
        }
    }
    let mut debts = Vec::new();
    for (currency, (mut creditors, mut debtors)) in currencies {
        while let (Some(to), Some(from)) = (largest(&mut creditors), largest(&mut debtors)) {
            let amount = to.1.min(from.1);
            debts.push(Debt {
                from: from.0,
                to: to.0,
                currency: currency.to_owned(),
                amount,
            });
            to.1 -= amount;
            from.1 -= amount;
            creditors.retain(|(_, left)| *left > 0);
            debtors.retain(|(_, left)| *left > 0);
        }
    }
    sorted(debts)
}

/// The largest amount, the lower id on a tie.
fn largest(list: &mut [(Uuid, i64)]) -> Option<&mut (Uuid, i64)> {
    list.iter_mut()
        .min_by_key(|(person, amount)| (Reverse(*amount), *person))
}

fn sorted(mut debts: Vec<Debt>) -> Vec<Debt> {
    debts.sort_by(|a, b| {
        a.currency
            .cmp(&b.currency)
            .then(b.amount.cmp(&a.amount))
            .then(a.from.cmp(&b.from))
            .then(a.to.cmp(&b.to))
    });
    debts
}
