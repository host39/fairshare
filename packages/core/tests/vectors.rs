//! Runs `spec/vectors.json`, which the apps' own ledger (`packages/ledger`) runs too, so a device
//! on its own and the server split and settle money the same way.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;

use fairshare_core::DomainError;
use fairshare_core::domains::activity::{Event, describe};
use fairshare_core::domains::balance::{
    Debt, Entry, GroupRef, Position, Sheet, nets, pairwise, simplify,
};
use fairshare_core::domains::expense::{
    BUILT_IN, ExpenseInput, Item, Payer, Recurrence, SplitInput, normalize,
};
use fairshare_core::domains::group::DefaultSplit;
use fairshare_core::domains::rates::RateTable;
use fairshare_core::shared::money::{Balances, CURRENCIES};
use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::{Value, json};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// One section of the file. An empty one would test nothing.
fn section(pointer: &str) -> TestResult<Vec<Value>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/vectors.json");
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let cases = file.pointer(pointer).and_then(Value::as_array);
    cases
        .filter(|cases| !cases.is_empty())
        .cloned()
        .ok_or_else(|| format!("{pointer} has no cases").into())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn id(value: &Value) -> Uuid {
    text(value).parse().unwrap_or_default()
}

fn number(value: &Value) -> i64 {
    value.as_i64().unwrap_or_default()
}

fn balances(balances: &Balances) -> Value {
    balances
        .iter()
        .map(|(currency, amount)| (currency.to_owned(), Value::from(amount)))
        .collect()
}

/// Balances of a case, without the settled amounts some of them list.
fn expected(all: &Value) -> Value {
    let open = |amounts: &Value| -> Value {
        let amounts = amounts.as_object().into_iter().flatten();
        amounts
            .filter(|(_, amount)| **amount != 0)
            .map(|(currency, amount)| (currency.clone(), amount.clone()))
            .collect()
    };
    let all = all.as_object().into_iter().flatten();
    all.map(|(id, amounts)| (id.clone(), open(amounts)))
        .filter(|(_, amounts)| amounts.as_object().is_some_and(|open| !open.is_empty()))
        .collect()
}

/// Balances per person or group, without settled ones.
fn open<'a>(all: impl IntoIterator<Item = (&'a Uuid, &'a Balances)>) -> Value {
    all.into_iter()
        .filter(|(_, amounts)| !amounts.is_settled())
        .map(|(id, amounts)| (id.to_string(), balances(amounts)))
        .collect()
}

fn entries(value: &Value) -> Vec<Entry> {
    let position = |share: &Value| Position {
        person: id(&share["userId"]),
        paid: number(&share["paid"]),
        owed: number(&share["owed"]),
    };
    list(value)
        .iter()
        .map(|entry| Entry {
            currency: text(&entry["currency"]),
            shares: list(&entry["shares"]).iter().map(position).collect(),
        })
        .collect()
}

fn debts(debts: &[Debt]) -> Value {
    debts
        .iter()
        .map(|debt| {
            json!({
                "from": debt.from.to_string(),
                "to": debt.to.to_string(),
                "currency": debt.currency,
                "amount": debt.amount,
            })
        })
        .collect()
}

/// Checks that `error` is the refusal a case expects.
fn assert_refused(case: &Value, error: Option<DomainError>) {
    let refusal = match error {
        Some(DomainError::Validation { field, message, .. }) => json!([field, message]),
        other => json!(format!("{other:?}")),
    };
    assert_eq!(refusal, json!([case["error"], case["message"]]), "{case}");
}

fn expense(case: &Value) -> ExpenseInput {
    let input = &case["input"];
    let or = |value: String, default: String| if value.is_empty() { default } else { value };
    ExpenseInput {
        description: or(text(&input["description"]), text(&case["name"])),
        currency: or(text(&input["currency"]), "USD".to_owned()),
        total: number(&input["total"]),
        date: text(&input["date"]),
        category: text(&input["category"]),
        notes: text(&input["notes"]),
        method: text(&input["method"]),
        recurrence: text(&input["recurrence"]),
        payers: list(&input["payers"])
            .iter()
            .map(|payer| Payer {
                person: id(&payer["userId"]),
                amount: number(&payer["amount"]),
            })
            .collect(),
        splits: list(&input["splits"])
            .iter()
            .map(|split| SplitInput {
                person: id(&split["userId"]),
                value: text(&split["value"]),
            })
            .collect(),
        items: list(&input["items"])
            .iter()
            .map(|item| Item {
                name: text(&item["name"]),
                amount: number(&item["amount"]),
                people: list(&item["userIds"]).iter().map(id).collect(),
            })
            .collect(),
        tax: number(&input["tax"]),
        tip: number(&input["tip"]),
        ..ExpenseInput::default()
    }
}

#[test]
fn splits() -> TestResult {
    for case in section("/splits")? {
        let today = match case["today"].as_str() {
            Some(today) => today.parse()?,
            None => jiff::Zoned::now().date(),
        };
        let input = expense(&case);
        let mut paid = BTreeMap::new();
        for payer in &input.payers {
            paid.insert(payer.person, payer.amount);
        }
        let result = normalize(input, today);
        if !case["error"].is_null() {
            assert_refused(&case, result.err());
            continue;
        }
        let content = result.map_err(|error| format!("{case}: {error}"))?;
        let owed: Value = content
            .shares
            .iter()
            .map(|share| (share.person.to_string(), Value::from(share.owed)))
            .collect();
        assert_eq!(owed, case["owed"], "{case}");
        for share in &content.shares {
            let expected = paid.get(&share.person).copied().unwrap_or(0);
            assert_eq!(share.paid, expected, "{case}");
            if let Some(value) = case["values"].get(share.person.to_string()) {
                assert_eq!(value, &json!(share.value), "{case}");
            }
        }
        for (field, value) in [
            ("description", content.description.as_str()),
            ("notes", content.notes.as_str()),
            ("method", content.method.as_str()),
            ("currency", content.currency),
        ] {
            let expected = case[field].as_str().unwrap_or(value);
            assert_eq!(value, expected, "{case}");
        }
    }
    Ok(())
}

#[test]
fn settles_groups() -> TestResult {
    for case in section("/balances")? {
        let entries = entries(&case["entries"]);
        let nets = nets(&entries);
        assert_eq!(open(&nets), expected(&case["nets"]), "{case}");
        assert_eq!(debts(&pairwise(&entries)), case["pairwise"], "{case}");
        assert_eq!(debts(&simplify(&nets)), case["simplified"], "{case}");
    }
    Ok(())
}

#[test]
fn sheets() -> TestResult {
    for case in section("/sheets")? {
        let mut groups = Vec::new();
        let mut ledger = HashMap::new();
        for group in list(&case["groups"]) {
            groups.push(GroupRef {
                id: id(&group["id"]),
                name: text(&group["name"]),
                simplify: group["simplify"] == true,
            });
            ledger.insert(id(&group["id"]), entries(&group["entries"]));
        }
        let direct = entries(&case["nonGroup"]);
        let sheet = Sheet::build(id(&case["me"]), &groups, &ledger, &direct);
        let friends: Value = sheet
            .friends
            .iter()
            .map(|(id, friend)| {
                let parts = json!({
                    "total": balances(&friend.total),
                    "byGroup": open(&friend.groups),
                    "nonGroup": balances(&friend.direct),
                });
                (id.to_string(), parts)
            })
            .collect();
        assert_eq!(friends, case["friends"], "{case}");
        assert_eq!(open(&sheet.groups), case["groupNets"], "{case}");
        let totals = sheet.totals();
        for (field, sum) in [
            ("net", totals.net),
            ("owed", totals.owed),
            ("owing", totals.owing),
        ] {
            assert_eq!(balances(&sum), case[field], "{field} of {case}");
        }
    }
    Ok(())
}

#[test]
fn repeats() -> TestResult {
    for case in section("/recurrence")? {
        let recurrence: Recurrence = text(&case["recurrence"]).parse()?;
        let start: Date = text(&case["start"]).parse()?;
        let mut date = start;
        for expected in list(&case["dates"]) {
            date = recurrence.next(date, start.day());
            assert_eq!(json!(date.to_string()), *expected, "{case}");
        }
    }
    Ok(())
}

#[test]
fn conversions() -> TestResult {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/vectors.json");
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let table = &file["conversions"]["table"];
    let rates = table["rates"].as_object().ok_or("no rates")?;
    let rates = rates
        .iter()
        .filter_map(|(code, rate)| Some((code.as_str(), rate.as_str()?)));
    let base = text(&table["base"]);
    let table = RateTable::new(&base, rates, None, Timestamp::UNIX_EPOCH).ok_or("no table")?;
    for case in section("/conversions/convert")? {
        let amount = &case["amount"];
        let converted = table.convert(
            number(&amount["minor"]),
            &text(&amount["currency"]),
            &text(&case["to"]),
        );
        assert_eq!(json!(converted), case["expect"], "{case}");
    }
    Ok(())
}

#[test]
fn default_splits() -> TestResult {
    let members = |value: &Value| list(value).iter().map(id).collect::<Vec<_>>();
    for case in section("/defaultSplits")? {
        let result = text(&case["split"]["method"]).parse().and_then(|method| {
            let values = case["split"]["values"].as_object();
            let values = values.into_iter().flatten();
            let split = DefaultSplit {
                method,
                values: values
                    .map(|(person, value)| (person.parse().unwrap_or_default(), text(value)))
                    .collect(),
            };
            split.validated(&members(&case["members"]))
        });
        if !case["error"].is_null() {
            assert_refused(&case, result.err());
            continue;
        }
        let split = result.map_err(|error| format!("{case}: {error}"))?;
        if !case["current"].is_null() {
            let fits = split.fits(&members(&case["current"]));
            assert_eq!(json!(fits), case["effective"], "{case}");
        }
    }
    Ok(())
}

#[test]
fn catalogs() -> TestResult {
    let currencies: Vec<Value> = CURRENCIES
        .iter()
        .map(|currency| {
            json!({
                "code": currency.code,
                "name": currency.name,
                "symbol": currency.symbol,
                "exponent": currency.exponent,
            })
        })
        .collect();
    assert_eq!(currencies, section("/currencies")?);
    let categories: Vec<Value> = BUILT_IN
        .iter()
        .map(|category| {
            json!({
                "id": category.id,
                "name": category.name,
                "group": category.group,
                "icon": category.icon,
            })
        })
        .collect();
    assert_eq!(categories, section("/categories")?);
    Ok(())
}

#[test]
fn feed() -> TestResult {
    for case in section("/activity")? {
        // The apps also describe events of a newer server. This one knows all of its own.
        let Ok(kind) = text(&case["kind"]).parse() else {
            assert_eq!(case["name"], "unknown kind");
            continue;
        };
        let mut event = Event::new(id(&case["actorId"]), kind);
        event.data = case["data"].as_object().cloned().unwrap_or_default();
        let summary = describe(&event, &text(&case["actor"]));
        assert_eq!(json!(summary), case["summary"], "{case}");
    }
    Ok(())
}
