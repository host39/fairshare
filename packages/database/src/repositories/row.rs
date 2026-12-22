//! Reading domain types from rows.

use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

use fairshare_core::DomainError;
use fairshare_core::shared::money;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use sqlx::Row;
use sqlx::postgres::PgRow;
use sqlx::types::Json;

/// Maps a failed statement to the error for `key`.
pub(crate) fn failed(key: &'static str) -> impl FnOnce(sqlx::Error) -> DomainError {
    move |error| DomainError::internal(key, error)
}

pub(crate) trait Columns {
    fn time(&self, name: &str) -> sqlx::Result<Timestamp>;
    fn maybe_time(&self, name: &str) -> sqlx::Result<Option<Timestamp>>;
    fn day(&self, name: &str) -> sqlx::Result<Date>;
    fn maybe_day(&self, name: &str) -> sqlx::Result<Option<Date>>;
    /// Text the domain parses.
    fn parsed<T: FromStr<Err: Display>>(&self, name: &str) -> sqlx::Result<T>;
    fn currency(&self, name: &str) -> sqlx::Result<&'static str>;
    /// A `bigint` or `integer` that is never negative.
    fn unsigned<T: TryFrom<i64, Error: Error + Send + Sync + 'static>>(
        &self,
        name: &str,
    ) -> sqlx::Result<T>;
    fn json<T: DeserializeOwned>(&self, name: &str) -> sqlx::Result<T>;
}

impl Columns for PgRow {
    fn time(&self, name: &str) -> sqlx::Result<Timestamp> {
        Ok(self.try_get::<jiff_sqlx::Timestamp, _>(name)?.to_jiff())
    }

    fn maybe_time(&self, name: &str) -> sqlx::Result<Option<Timestamp>> {
        let time = self.try_get::<Option<jiff_sqlx::Timestamp>, _>(name)?;
        Ok(time.map(jiff_sqlx::Timestamp::to_jiff))
    }

    fn day(&self, name: &str) -> sqlx::Result<Date> {
        Ok(self.try_get::<jiff_sqlx::Date, _>(name)?.to_jiff())
    }

    fn maybe_day(&self, name: &str) -> sqlx::Result<Option<Date>> {
        let day = self.try_get::<Option<jiff_sqlx::Date>, _>(name)?;
        Ok(day.map(jiff_sqlx::Date::to_jiff))
    }

    fn parsed<T: FromStr<Err: Display>>(&self, name: &str) -> sqlx::Result<T> {
        let text: &str = self.try_get(name)?;
        text.parse()
            .map_err(|error: T::Err| undecodable(name, error.to_string()))
    }

    fn currency(&self, name: &str) -> sqlx::Result<&'static str> {
        let code: &str = self.try_get(name)?;
        money::lookup(code)
            .map(|currency| currency.code)
            .ok_or_else(|| undecodable(name, code))
    }

    fn unsigned<T: TryFrom<i64, Error: Error + Send + Sync + 'static>>(
        &self,
        name: &str,
    ) -> sqlx::Result<T> {
        let number = match self.try_get::<i64, _>(name) {
            Err(sqlx::Error::ColumnDecode { .. }) => i64::from(self.try_get::<i32, _>(name)?),
            number => number?,
        };
        T::try_from(number).map_err(|error| undecodable(name, error))
    }

    fn json<T: DeserializeOwned>(&self, name: &str) -> sqlx::Result<T> {
        Ok(self.try_get::<Json<T>, _>(name)?.0)
    }
}

pub(crate) fn undecodable(
    column: &str,
    source: impl Into<Box<dyn Error + Send + Sync>>,
) -> sqlx::Error {
    sqlx::Error::ColumnDecode {
        index: column.to_owned(),
        source: source.into(),
    }
}
