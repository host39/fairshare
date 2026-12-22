use std::str::FromStr;

use jiff::ToSpan;
use jiff::civil::Date;

/// How many missed dates a series books at most when it fell behind. Older ones are skipped, so
/// a series that starts long ago cannot flood a group.
pub const CATCH_UP: usize = 12;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Recurrence {
    #[default]
    None,
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
}

impl Recurrence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Weekly => "weekly",
            Self::Biweekly => "biweekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }

    /// The date after `date`. Monthly and yearly series fall on `anchor`, the day of the month
    /// they started on, or on the last day of a shorter month: from 31 January to 28 February to
    /// 31 March.
    pub fn next(self, date: Date, anchor: i8) -> Date {
        let span = match self {
            Self::None => return date,
            Self::Weekly => return date.saturating_add(1.week()),
            Self::Biweekly => return date.saturating_add(2.weeks()),
            Self::Monthly => 1.month(),
            Self::Yearly => 1.year(),
        };
        let first = date.first_of_month().saturating_add(span);
        let day = anchor.clamp(1, first.days_in_month());
        first.with().day(day).build().unwrap_or(first)
    }

    /// The dates from `next` to `today`, only the latest [`CATCH_UP`] of them, and the first date
    /// after `today`.
    pub fn missed(self, mut next: Date, today: Date, anchor: i8) -> (Vec<Date>, Date) {
        let mut dates = Vec::new();
        while self != Self::None && next <= today {
            if dates.len() == CATCH_UP {
                dates.remove(0);
            }
            dates.push(next);
            next = self.next(next, anchor);
        }
        (dates, next)
    }
}

impl FromStr for Recurrence {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "none" => Ok(Self::None),
            "weekly" => Ok(Self::Weekly),
            "biweekly" => Ok(Self::Biweekly),
            "monthly" => Ok(Self::Monthly),
            "yearly" => Ok(Self::Yearly),
            other => Err(other.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn catches_up_on_a_few_dates() {
        let weekly = Recurrence::Weekly;
        let (dates, next) = weekly.missed(date(2027, 1, 1), date(2027, 1, 15), 1);
        assert_eq!(
            dates,
            [date(2027, 1, 1), date(2027, 1, 8), date(2027, 1, 15)]
        );
        assert_eq!(next, date(2027, 1, 22));

        let (dates, next) = weekly.missed(date(2020, 1, 1), date(2027, 1, 1), 1);
        assert_eq!(dates.len(), CATCH_UP);
        assert!(next > date(2027, 1, 1));

        let (dates, _) = Recurrence::Monthly.missed(date(2028, 2, 29), date(2028, 4, 1), 31);
        assert_eq!(dates, [date(2028, 2, 29), date(2028, 3, 31)]);
        let none = Recurrence::None.missed(date(2020, 1, 1), date(2027, 1, 1), 1);
        assert_eq!(none, (Vec::new(), date(2020, 1, 1)));
    }
}
