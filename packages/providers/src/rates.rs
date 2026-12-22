use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use fairshare_core::domains::rates::{RateSource, RateTable};
use fairshare_core::{DomainError, DomainResult};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::http::{Unusable, body, client, refused};

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BODY: usize = 1024 * 1024;

/// Rates from an address that answers in the format of ExchangeRate-API (`open.er-api.com`) or
/// Frankfurter (`frankfurter.dev`, which can be self-hosted).
pub struct HttpRates {
    client: Client,
    url: Url,
}

impl HttpRates {
    pub fn new(url: Url) -> DomainResult<Self> {
        Ok(Self {
            client: client()?,
            url,
        })
    }
}

#[async_trait]
impl RateSource for HttpRates {
    async fn fetch(&self) -> DomainResult<RateTable> {
        let response = self
            .client
            .get(self.url.clone())
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|error| DomainError::internal("rates.fetch.failed", error.without_url()))?;
        if response.status() != StatusCode::OK {
            return Err(refused("rates.fetch.refused", response.status()));
        }
        let body = body(response, MAX_BODY, "rates.fetch.unreadable").await?;
        parse(&body, Timestamp::now())
            .map_err(|problem| DomainError::internal("rates.fetch.unusable", Unusable(problem)))
    }
}

/// Both formats. A rate stays the text it was sent as, so it is never rounded to a float.
#[derive(Deserialize)]
struct Answer<'a> {
    result: Option<&'a str>,
    #[serde(alias = "base")]
    base_code: Option<&'a str>,
    date: Option<Date>,
    time_last_update_unix: Option<i64>,
    #[serde(borrow, default)]
    rates: BTreeMap<&'a str, &'a RawValue>,
}

impl Answer<'_> {
    fn published(&self) -> Option<Timestamp> {
        if let Some(seconds) = self.time_last_update_unix {
            return Timestamp::from_second(seconds).ok();
        }
        let day = self.date?.to_zoned(TimeZone::UTC).ok()?;
        Some(day.timestamp())
    }
}

fn parse(body: &[u8], now: Timestamp) -> Result<RateTable, &'static str> {
    let answer: Answer<'_> = serde_json::from_slice(body).map_err(|_| "not a known format")?;
    if answer.result.is_some_and(|result| result != "success") {
        return Err("the provider reports an error");
    }
    let base = answer.base_code.ok_or("no base currency")?;
    let rates = answer.rates.iter().map(|(code, rate)| (*code, rate.get()));
    RateTable::new(base, rates, answer.published(), now).ok_or("no usable rates")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(table: &RateTable, code: &str) -> Option<String> {
        table.rates.get(code).map(ToString::to_string)
    }

    #[test]
    fn reads_both_formats_exactly() -> Result<(), &'static str> {
        let now = Timestamp::UNIX_EPOCH;
        let open = br#"{"result":"success","provider":"x","time_last_update_unix":1795996801,
            "base_code":"USD","rates":{"USD":1,"EUR":0.912345,"JPY":159.07,"XAU":0.0004,"BTC":1e-5}}"#;
        let table = parse(open, now)?;
        assert_eq!(table.base, "USD");
        assert_eq!(table.published.as_second(), 1_795_996_801);
        assert_eq!(rate(&table, "EUR").as_deref(), Some("0.912345000000"));
        assert_eq!(rate(&table, "JPY").as_deref(), Some("159.070000000000"));
        assert!(!table.has("XAU"));

        let frankfurter = br#"{"amount":1.0,"base":"EUR","date":"2026-11-24","rates":{"USD":1.0963,"GBP":0.8371}}"#;
        let table = parse(frankfurter, now)?;
        assert_eq!(table.base, "EUR");
        assert_eq!(table.published.to_string(), "2026-11-24T00:00:00Z");
        assert_eq!(table.rates.len(), 3);
        Ok(())
    }

    #[test]
    fn refuses_answers_without_rates() {
        for body in [
            r#"{"result":"error","error-type":"unsupported-code"}"#,
            r#"{"base":"USD","rates":{}}"#,
            r#"{"rates":{"EUR":1}}"#,
            "<html>",
        ] {
            assert!(
                parse(body.as_bytes(), Timestamp::UNIX_EPOCH).is_err(),
                "{body}"
            );
        }
    }
}
